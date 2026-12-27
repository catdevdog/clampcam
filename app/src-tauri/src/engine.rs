//! 폰을 찾아 연결하고, 받은 영상을 가상 카메라와 화면에 나눠 줌.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::SeqCst};
use std::sync::{Arc, Condvar, Mutex};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use clampcam_core::adb::Adb;
use clampcam_core::identity::{Id, Store};
use clampcam_core::link::{this_pc, Link, Links, Route, Ways};
use clampcam_core::message::{Set, Start, State};
use clampcam_core::pair::{parse_addr, Pairing};
use clampcam_core::receive::{receive, End, Event, Remote};
use clampcam_core::session::{ConnectError, Path, Pc};
use clampcam_core::tether::carries_internet;
use clampcam_core::trouble::Trouble;
use qrcode::{Color, EcLevel, QrCode};
use serde::Serialize;

use crate::camera::{Feed, Output};
use crate::log::Log;
use crate::preview::Preview;
use crate::tools;
use crate::view::*;

const SETTINGS: &str = "settings.json";
/// 연결하지 못했을 때 다시 해 볼 때까지.
const RETRY: Duration = Duration::from_millis(700);

/// 화면에 알리는 것.
#[derive(Clone, Serialize)]
#[serde(tag = "t", rename_all = "snake_case")]
pub enum Message {
    View { view: Box<View> },
    /// 1초마다. 모두 실제로 잰 값.
    Tick { fps: f32, mbps: f32, latency: Option<f32> },
    /// 내보내는 중에 창을 닫으려 함.
    Closing,
}

pub enum Fault {
    Trouble(Trouble),
    Decoder(String),
}

impl From<Trouble> for Fault {
    fn from(t: Trouble) -> Fault {
        Fault::Trouble(t)
    }
}

type Tell = Box<dyn Fn(Message) + Send>;

pub struct Engine {
    store: Store,
    pc: Arc<Pc>,
    links: Links,
    remote: Remote,
    output: Output,
    pub preview: Preview,
    pub log: Log,
    view: Mutex<View>,
    tell: Mutex<Option<Tell>>,
    pairing: Mutex<Option<Arc<Pairing>>>,
    /// 등록 화면을 열고 닫을 때마다 늘어남. 이전 화면의 등록 스레드를 멈추는 데 씀.
    pairing_turn: AtomicU64,
    /// 다음에 연결할 때 폰에서 앱이 닫혀 있으면 엶.
    open_app: AtomicBool,
    leave: AtomicBool,
    quitting: AtomicBool,
    wake: (Mutex<bool>, Condvar),
    ended: (Mutex<bool>, Condvar),
}

impl Engine {
    pub fn start() -> Result<Arc<Engine>, String> {
        let store = Store::open().map_err(|e| e.to_string())?;
        let log = Log::new(&store.file("log.txt"));
        let pc = Arc::new(this_pc(&store).map_err(|e| e.to_string())?);
        // 설정 파일이 손상됐으면 기본값으로 다시 시작함.
        let settings = store.read::<Settings>(SETTINGS).unwrap_or_default().checked();
        let phones = store.phones().map_err(|e| e.to_string())?;
        let links = Links::new(store.clone(), pc.clone(), Ways::default()).map_err(|e| e.explain())?;
        let start = Start {
            lens: String::new(),
            width: settings.width,
            height: settings.height,
            fps: settings.fps,
            bitrate: settings.mbps * 1_000_000,
        };
        let view = View {
            version: env!("CARGO_PKG_VERSION"),
            camera: Camera::Checking,
            phase: Phase::Searching,
            link: None,
            usb: None,
            wifi: None,
            stream: None,
            on: settings.auto,
            since: None,
            phones: phones.into_iter().map(|p| Registered { id: p.id, name: p.name }).collect(),
            settings,
            qr: None,
            download: Download::Idle,
        };
        let engine = Arc::new_cyclic(|me: &std::sync::Weak<Engine>| {
            let me = me.clone();
            let output = Output::start(move |camera| {
                if let Some(engine) = me.upgrade() {
                    engine.camera_changed(camera);
                }
            });
            output.turn(view.settings.mirror, view.settings.upside_down);
            output.switch(view.on);
            Engine {
                store,
                pc,
                links,
                remote: Remote::new(start),
                output,
                preview: Preview::default(),
                log,
                view: Mutex::new(view),
                tell: Mutex::default(),
                pairing: Mutex::default(),
                pairing_turn: AtomicU64::default(),
                open_app: AtomicBool::new(true),
                leave: AtomicBool::default(),
                quitting: AtomicBool::default(),
                wake: Default::default(),
                ended: Default::default(),
            }
        });
        engine.output.check();
        let me = engine.clone();
        thread::spawn(move || {
            me.run();
            *me.ended.0.lock().unwrap() = true;
            me.ended.1.notify_all();
        });
        Ok(engine)
    }

    /// 연결과 카메라를 정리함. 다른 앱과 폰이 끝난 것을 바로 알 수 있음.
    pub fn stop(&self) {
        self.quitting.store(true, SeqCst);
        self.wake();
        self.output.close();
        let ended = self.ended.0.lock().unwrap();
        let _ = self.ended.1.wait_timeout_while(ended, Duration::from_millis(1500), |ended| !*ended);
    }

    /// 화면이 상태를 받기 시작함. 화면을 새로 고치면 새 화면으로 바뀜.
    pub fn watch(&self, tell: Tell) {
        let view = self.view.lock().unwrap();
        tell(Message::View { view: Box::new(view.clone()) });
        *self.tell.lock().unwrap() = Some(tell);
    }

    pub fn tell(&self, message: Message) {
        if let Some(tell) = &*self.tell.lock().unwrap() {
            tell(message);
        }
    }

    pub fn is_live(&self) -> bool {
        self.view.lock().unwrap().since.is_some()
    }

    /// 바뀐 것이 있을 때만 화면에 알림.
    fn update<T>(&self, change: impl FnOnce(&mut View) -> T) -> T {
        let mut view = self.view.lock().unwrap();
        let before = view.clone();
        let result = change(&mut view);
        let live = view.on
            && view.camera == Camera::Ready
            && view.link.as_ref().is_some_and(|l| l.state.is_some())
            && view.phase != Phase::Stopped;
        view.since = if live { view.since.or_else(now_ms) } else { None };
        if *view != before {
            self.tell(Message::View { view: Box::new(view.clone()) });
        }
        result
    }

    fn camera_changed(&self, camera: Camera) {
        self.log.add(&format!("가상 카메라: {camera:?}"));
        let ready = camera == Camera::Ready;
        self.update(|v| v.camera = camera);
        if ready {
            self.remote.request_keyframe();
        }
    }

    // 화면에서 누르는 것

    pub fn switch(&self, on: bool) {
        self.log.add(if on { "송출 켬" } else { "송출 끔" });
        self.output.switch(on);
        self.update(|v| v.on = on);
    }

    /// 폰에서 중지했거나 앱이 닫혀 있을 때 다시 시작함.
    pub fn retry(&self) {
        self.open_app.store(true, SeqCst);
        self.wake();
    }

    pub fn lens(&self, id: String) {
        self.remote.change(|s| s.lens = id);
    }

    pub fn adjust(&self, set: Set) {
        self.remote.set(set.clone());
        // 폰은 PC가 바꾼 값을 되돌려 보내지 않음.
        self.update(|v| {
            let Some(state) = v.link.as_mut().and_then(|l| l.state.as_mut()) else { return };
            state.zoom = set.zoom.unwrap_or(state.zoom);
            state.ev = set.ev.unwrap_or(state.ev);
            state.focus_lock = set.focus_lock.unwrap_or(state.focus_lock);
            state.wb_lock = set.wb_lock.unwrap_or(state.wb_lock);
            state.torch = set.torch.unwrap_or(state.torch);
        });
    }

    pub fn change_settings(&self, new: Settings) -> Result<(), String> {
        let new = new.checked();
        self.output.turn(new.mirror, new.upside_down);
        self.remote.change(|s| {
            (s.width, s.height, s.fps, s.bitrate) = (new.width, new.height, new.fps, new.mbps * 1_000_000)
        });
        self.update(|v| v.settings = new.clone());
        self.store.save(SETTINGS, &new).map_err(|e| e.to_string())
    }

    pub fn open_preview(&self, send: Box<dyn Fn(Vec<u8>) + Send>) {
        self.preview.open(send);
        self.remote.request_keyframe();
    }

    pub fn seen(&self, count: u32) {
        if self.preview.seen(count) {
            self.remote.request_keyframe();
        }
    }

    pub fn pick(&self, serial: String) {
        self.links.pick(serial);
        self.wake();
    }

    pub fn ask_again(&self) {
        if let Err(e) = Adb::find().and_then(|adb| adb.ask_again()) {
            self.log.add(&format!("허용 창을 다시 띄우지 못함: {e}"));
        }
    }

    pub fn forget(&self, id: Id) -> Result<(), String> {
        self.store.forget(id).map_err(|e| e.to_string())?;
        self.refresh_phones();
        // 케이블로 쓰는 중이면 등록과 상관없이 계속 쓸 수 있음.
        if self.view.lock().unwrap().link.as_ref().is_some_and(|l| l.route != Route::Cable) {
            self.leave.store(true, SeqCst);
        }
        Ok(())
    }

    pub fn install(&self) -> Result<(), &'static str> {
        self.output.install()
    }

    pub fn uninstall(&self) -> Result<(), &'static str> {
        self.output.uninstall()
    }

    /// Google에서 Android 도구를 받음.
    pub fn download(&self) {
        let started = self.update(|v| std::mem::replace(&mut v.download, Download::Running) != Download::Running);
        if !started {
            return;
        }
        let result = tools::download(&self.store.tools());
        if let Err(e) = &result {
            self.log.add(&format!("Android 도구를 받지 못함: {e}"));
        }
        self.update(|v| v.download = if result.is_ok() { Download::Idle } else { Download::Failed });
        self.wake();
    }

    // 등록

    /// QR 코드를 보여 주는 동안 코드를 읽은 폰을 등록함.
    pub fn pair(self: &Arc<Self>, on: bool) {
        let turn = self.pairing_turn.fetch_add(1, SeqCst) + 1;
        if !on {
            *self.pairing.lock().unwrap() = None;
            self.update(|v| v.qr = None);
            return;
        }
        let me = self.clone();
        thread::spawn(move || {
            let current = || me.pairing_turn.load(SeqCst) == turn;
            while current() {
                let pairing = match Pairing::start(me.pc.clone()) {
                    Ok(p) => Arc::new(p),
                    Err(e) => return me.log.add(&format!("등록을 시작하지 못함: {e}")),
                };
                {
                    let mut now = me.pairing.lock().unwrap();
                    if !current() {
                        return;
                    }
                    *now = Some(pairing.clone());
                    me.update(|v| v.qr = Some(draw(&pairing.text())));
                }
                // 등록하면 코드를 새로 만듦. 한 코드는 한 번만 씀.
                while current() && !pairing.found().into_iter().any(|a| me.register(&pairing, a).is_ok_and(|done| done)) {
                    thread::sleep(Duration::from_millis(300));
                }
            }
        });
    }

    fn register(&self, pairing: &Pairing, addr: std::net::SocketAddr) -> Result<bool, ConnectError> {
        let Some(phone) = pairing.try_at(addr)? else { return Ok(false) };
        self.log.add(&format!("등록함: {}", phone.name));
        self.store.remember(phone).map_err(ConnectError::Io)?;
        self.refresh_phones();
        self.wake();
        Ok(true)
    }

    /// 사용자가 적은 주소로 연결함. 등록한 폰이면 바로, 아니면 QR 코드를 읽은 폰만.
    pub fn connect_to(&self, text: &str) -> Result<(), &'static str> {
        let addr = parse_addr(text).ok_or("invalid")?;
        self.links.try_address(Some(addr));
        self.wake();
        let pairing = self.pairing.lock().unwrap().clone();
        match pairing.map(|p| self.register(&p, addr)) {
            Some(Ok(true)) => return Ok(()),
            Some(Err(ConnectError::Busy)) => return Err("busy"),
            Some(Err(ConnectError::VersionMismatch { .. })) => return Err("version"),
            Some(Err(_)) => return Err("unreachable"),
            Some(Ok(false)) | None => {}
        }
        // 이미 등록한 폰이면 곧 연결됨.
        let until = Instant::now() + Duration::from_secs(6);
        while Instant::now() < until {
            if self.view.lock().unwrap().link.is_some() {
                return Ok(());
            }
            thread::sleep(Duration::from_millis(100));
        }
        Err("not_scanned")
    }

    fn refresh_phones(&self) {
        if let Ok(phones) = self.store.phones() {
            self.update(|v| v.phones = phones.into_iter().map(|p| Registered { id: p.id, name: p.name }).collect());
        }
    }

    // 연결

    fn wake(&self) {
        *self.wake.0.lock().unwrap() = true;
        self.wake.1.notify_all();
    }

    /// 깨우거나 시간이 지날 때까지 기다림.
    fn wait(&self, limit: Duration) {
        let woken = self.wake.0.lock().unwrap();
        let (mut woken, _) = self.wake.1.wait_timeout_while(woken, limit, |woken| !*woken).unwrap();
        *woken = false;
    }

    fn run(&self) {
        while !self.quitting.load(SeqCst) {
            let open_app = self.open_app.load(SeqCst);
            let opening = |phone: &str| {
                let phone = Some(phone.to_owned());
                self.update(|v| v.usb = Some(Issue { code: "opening", phone, ..Issue::default() }));
            };
            let link = match self.links.open(open_app, opening) {
                Ok(link) => link,
                Err(trouble) => {
                    self.failed(&trouble);
                    self.wait(RETRY);
                    continue;
                }
            };
            self.open_app.store(false, SeqCst);
            self.leave.store(false, SeqCst);
            match self.show(link) {
                Ok(End::Stopped) => {
                    self.log.add("폰에서 중지함");
                    self.output.stopped();
                    self.update(|v| v.phase = Phase::Stopped);
                    self.wait(Duration::MAX);
                    self.update(|v| (v.phase, v.link) = (Phase::Searching, None));
                    continue;
                }
                Ok(End::Done | End::Phone) => {
                    self.log.add("연결 끝");
                    self.update(|v| (v.phase, v.link) = (Phase::Searching, None));
                }
                Err(Fault::Trouble(Trouble::NoLens { .. })) if !self.remote.wanted().lens.is_empty() => {
                    // 다른 폰으로 바뀜.
                    self.remote.change(|s| s.lens.clear());
                    continue;
                }
                Err(Fault::Trouble(trouble)) => {
                    self.log.add(&format!("영상 문제: {trouble}"));
                    // 끊긴 것은 다시 연결할 때 나오는 문제로 알림.
                    let stream = issues(&trouble).2.filter(|i| i.code != "lost");
                    self.update(|v| (v.phase, v.link, v.stream) = (Phase::Searching, None, stream));
                }
                Err(Fault::Decoder(e)) => {
                    self.log.add(&format!("영상을 풀지 못함: {e}"));
                    self.update(|v| (v.phase, v.link) = (Phase::Searching, None));
                }
            }
            self.output.lost();
            self.wait(RETRY);
        }
    }

    fn failed(&self, trouble: &Trouble) {
        let (usb, wifi, stream) = issues(trouble);
        let code = usb.as_ref().map(|i| i.code);
        if matches!(code, Some("no_device" | "debugging_off" | "unauthorized")) {
            // 케이블을 새로 꽂으면 폰에서 앱을 열어 줌.
            self.open_app.store(true, SeqCst);
        }
        let changed = self.update(|v| {
            let before = (v.usb.clone(), v.wifi.clone());
            let changed = before.0.map(|i| i.code) != code || before.1.map(|i| i.code) != wifi.as_ref().map(|i| i.code);
            (v.phase, v.link, v.usb, v.wifi, v.stream) = (Phase::Searching, None, usb, wifi, stream);
            changed
        });
        if changed {
            self.log.add(&format!("연결하지 못함: {trouble}"));
        }
    }

    fn show(&self, link: Link) -> Result<End, Fault> {
        let mut feed = Feed::default();
        let mut linked: Option<Linked> = None;
        let mut ticks = 0u32;
        self.preview.reset();
        receive(&self.links, link, &self.remote, |event| {
            match event {
                Event::Linked(link) => {
                    let phone = &link.session.phone;
                    let path = match link.route {
                        Route::Cable => "USB로",
                        Route::Tether => "USB 테더링으로",
                        Route::Wifi => "Wi-Fi로",
                    };
                    self.log.add(&format!("{}에 {path} 연결됨 (앱 {})", phone.name, phone.app));
                    self.refresh_phones();
                    let new = Linked {
                        phone: phone.name.clone(),
                        route: link.route,
                        internet: match link.session.path {
                            Path::Network(addr, _) if link.route == Route::Tether => carries_internet(addr),
                            _ => false,
                        },
                        lenses: phone.lenses.clone(),
                        state: None,
                        // 길만 바뀌고 폰은 같음.
                        battery: linked.as_ref().and_then(|l| l.battery),
                    };
                    self.update(|v| {
                        (v.phase, v.usb, v.wifi) = (Phase::Linked, None, None);
                        // 카메라 문제로 되풀이하는 중이면 영상이 나올 때까지 그 문제를 계속 보여 줌.
                        if v.stream.is_none() {
                            let state = v.link.take().and_then(|l| l.state);
                            v.link = Some(Linked { state, ..new.clone() });
                        }
                    });
                    linked = Some(new);
                }
                Event::State(state) => {
                    self.log.add(&describe(state));
                    let link = linked.clone().map(|l| Linked { state: Some(state.clone()), ..l });
                    self.update(|v| (v.phase, v.link, v.stream) = (Phase::Linked, link, None));
                }
                Event::Battery(battery) => {
                    if let Some(link) = &mut linked {
                        link.battery = Some(battery);
                    }
                    self.update(|v| {
                        if let Some(link) = &mut v.link {
                            link.battery = Some(battery);
                        }
                    });
                }
                Event::Data { bytes, kind } => {
                    self.preview.data(kind, bytes);
                    feed.data(&self.output, kind, bytes).map_err(Fault::Decoder)?;
                }
                Event::Tick(session) => {
                    let s = session.summary();
                    self.tell(Message::Tick { fps: s.fps, mbps: s.mbps, latency: s.latency_p50_ms });
                    if ticks.is_multiple_of(30) {
                        let ms = |v: Option<f32>| v.map_or("?".into(), |v| format!("{v:.0}"));
                        let (p50, p95) = (ms(s.latency_p50_ms), ms(s.latency_p95_ms));
                        self.log.add(&format!("{:.1}fps {:.1}Mbps 지연 {p50}/{p95}ms", s.fps, s.mbps));
                    }
                    ticks += 1;
                }
                Event::Lost => {
                    self.log.add("끊김. 다른 길을 찾는 중");
                    self.output.lost();
                    self.update(|v| v.phase = Phase::Lost);
                }
            }
            Ok(!self.leave.load(SeqCst) && !self.quitting.load(SeqCst))
        })
    }
}

fn describe(s: &State) -> String {
    format!("영상: {} {}x{} {}fps", s.lens, s.width, s.height, s.fps)
}

fn now_ms() -> Option<u64> {
    SystemTime::now().duration_since(UNIX_EPOCH).ok().map(|d| d.as_millis() as u64)
}

/// 이어진 어두운 칸을 한 번에 그림.
pub fn draw(text: &str) -> Qr {
    let code = QrCode::with_error_correction_level(text, EcLevel::M).expect("등록 정보는 항상 QR 코드에 들어감");
    let size = code.width();
    let mut path = String::new();
    for (y, row) in code.to_colors().chunks(size).enumerate() {
        let mut x = 0;
        while x < size {
            let run = row[x..].iter().take_while(|c| **c == Color::Dark).count();
            if run > 0 {
                path += &format!("M{x} {y}h{run}v1h-{run}z");
            }
            x += run.max(1);
        }
    }
    Qr { size, path }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn draws_every_dark_module_of_the_code() {
        let qr = draw("clampcam:1:AAAA");
        let code = QrCode::with_error_correction_level("clampcam:1:AAAA", EcLevel::M).unwrap();
        let dark = code.to_colors().iter().filter(|c| **c == Color::Dark).count();
        let runs = qr.path.split('h').skip(1).step_by(2).map(|s| s.split('v').next().unwrap().parse::<usize>().unwrap());
        assert_eq!(runs.sum::<usize>(), dark);
        assert_eq!(qr.size, code.width());
    }
}
