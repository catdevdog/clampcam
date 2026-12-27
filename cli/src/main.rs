#[cfg(windows)]
mod camera;
#[cfg(not(windows))]
mod camera {
    pub fn run(_: &str, _: &super::Options) -> super::Result<()> {
        Err("가상 카메라는 Windows 11에서만 쓸 수 있습니다.".into())
    }
}

mod pair;

use std::error::Error;
use std::fs::File;
use std::io::{self, Write};
use std::net::SocketAddr;
use std::process::{self, Child, ExitCode, Stdio};
use std::sync::Arc;
use std::time::{Duration, Instant};

use clampcam_core::adb::{Adb, DeviceState, Problem};
use clampcam_core::identity::Store;
use clampcam_core::link::{this_pc, Link, Links, Route, Ways};
use clampcam_core::message::{Battery, Start, State};
use clampcam_core::pair::parse_addr;
use clampcam_core::receive::{receive, End, Event, Remote};
use clampcam_core::session::Session;
use clampcam_core::trouble::Trouble;

const HELP: &str = "\
Clampcam: Android 폰을 PC 카메라로 사용하는 터미널 도구

사용법:
  clampcam-cli install          카메라를 Windows에 등록 (한 번만, 관리자 권한 필요)
  clampcam-cli camera [옵션]    폰을 카메라로 사용. Zoom, OBS 등에서 Clampcam 선택
  clampcam-cli uninstall        카메라 등록 해제
  clampcam-cli pair             Wi-Fi로 쓸 폰을 QR 코드로 등록 (폰마다 한 번만)
  clampcam-cli unpair <이름>    폰 등록 해제
  clampcam-cli devices          연결했거나 등록한 폰 목록
  clampcam-cli view [옵션]      ffplay 창으로 보기
  clampcam-cli receive [옵션]   수신 상태만 표시하거나 저장

옵션:
  --usb, --wifi       한 가지 방법으로만 연결. 기본값은 USB를 먼저 쓰고, 없으면 USB 테더링, Wi-Fi 순서
  --serial <번호>     사용할 USB 폰 (여러 대일 때)
  --addr <주소:포트>  pair에서는 폰을 자동으로 찾지 못할 때 폰에 표시된 주소.
                      그 밖에는 adb 없이 직접 접속 (테스트용)
  --lens <번호>       기본값: 첫 번째 렌즈
  --size <가로x세로>  기본값: 1920x1080
  --fps <숫자>        기본값: 30
  --bitrate <Mbps>    기본값: 8
  --out <파일|->      receive 전용. 받은 H.264를 저장하거나 표준 출력으로 내보냄
  --seconds <숫자>    지정한 시간이 지나면 종료
";

type Result<T> = std::result::Result<T, Box<dyn Error>>;

struct Options {
    serial: Option<String>,
    addr: Option<SocketAddr>,
    usb: bool,
    wifi: bool,
    lens: Option<String>,
    size: (u32, u32),
    fps: u32,
    mbps: f32,
    out: Option<String>,
    seconds: Option<u64>,
}

impl Options {
    /// 지금부터 세어 끝낼 시각.
    fn deadline(&self) -> Option<Instant> {
        self.seconds.map(|s| Instant::now() + Duration::from_secs(s))
    }

    fn links(&self) -> Result<Links> {
        let store = Store::open()?;
        let pc = Arc::new(this_pc(&store)?);
        let ways = Ways { usb: !self.wifi, wifi: !self.usb, serial: self.serial.clone(), addr: self.addr };
        Ok(Links::new(store, pc, ways)?)
    }

    fn start(&self) -> Start {
        Start {
            lens: self.lens.clone().unwrap_or_default(),
            width: self.size.0,
            height: self.size.1,
            fps: self.fps,
            bitrate: (self.mbps * 1e6) as u32,
        }
    }
}

fn passed(deadline: Option<Instant>) -> bool {
    deadline.is_some_and(|t| Instant::now() >= t)
}

/// 영상을 보여 주는 ffplay. 끝나면 창도 닫음.
struct Player(Child);

impl Player {
    fn open(fps: u32, title: &str) -> Result<Player> {
        // H.264에는 시간 정보가 없어, 실제보다 빠르다고 알려야 받는 즉시 표시함.
        let rate = (fps * 2).to_string();
        let child = process::Command::new("ffplay")
            .args(["-hide_banner", "-loglevel", "error", "-fflags", "nobuffer", "-flags", "low_delay"])
            .args(["-probesize", "32", "-sync", "video", "-framerate", &rate, "-window_title", title])
            .args(["-f", "h264", "-i", "-"])
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .spawn()
            .map_err(|e| match e.kind() {
                io::ErrorKind::NotFound => "ffplay를 찾을 수 없습니다.\nFFmpeg를 설치하세요.".into(),
                _ => format!("ffplay를 실행할 수 없습니다: {e}"),
            })?;
        Ok(Player(child))
    }
}

impl Drop for Player {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{}", explain(&*e));
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<()> {
    use lexopt::prelude::*;
    let mut args = lexopt::Parser::from_env();
    let mut command = None;
    let mut name = None;
    let mut o = Options {
        serial: None,
        addr: None,
        usb: false,
        wifi: false,
        lens: None,
        size: (1920, 1080),
        fps: 30,
        mbps: 8.0,
        out: None,
        seconds: None,
    };
    while let Some(arg) = args.next()? {
        match arg {
            Long("help") | Short('h') => {
                print!("{HELP}");
                return Ok(());
            }
            Long("version") => {
                println!("{}", env!("CARGO_PKG_VERSION"));
                return Ok(());
            }
            Long("serial") => o.serial = Some(args.value()?.string()?),
            Long("addr") => o.addr = Some(args.value()?.parse_with(|s| {
                parse_addr(s).ok_or("192.168.0.5:28470 형식으로 입력하세요")
            })?),
            Long("usb") => o.usb = true,
            Long("wifi") => o.wifi = true,
            Long("lens") => o.lens = Some(args.value()?.string()?),
            Long("size") => o.size = args.value()?.parse_with(parse_size)?,
            Long("fps") => o.fps = args.value()?.parse()?,
            Long("bitrate") => o.mbps = args.value()?.parse()?,
            Long("out") => o.out = Some(args.value()?.string()?),
            Long("seconds") => o.seconds = Some(args.value()?.parse()?),
            Value(v) if command.is_none() => command = Some(v.string()?),
            Value(v) if name.is_none() && command.as_deref() == Some("unpair") => name = Some(v.string()?),
            _ => return Err(arg.unexpected().into()),
        }
    }
    match command.as_deref() {
        Some("devices") => devices(),
        Some("pair") => pair::run(&o),
        Some("unpair") => unpair(name.as_deref()),
        Some("receive") => show(&o, false),
        Some("view") => show(&o, true),
        Some(c @ ("install" | "camera" | "uninstall")) => camera::run(c, &o),
        Some(other) => Err(format!("모르는 명령입니다: {other}\n\n{HELP}").into()),
        None => {
            print!("{HELP}");
            Ok(())
        }
    }
}

fn parse_size(s: &str) -> std::result::Result<(u32, u32), String> {
    s.split_once('x')
        .and_then(|(w, h)| Some((w.parse().ok()?, h.parse().ok()?)))
        .ok_or_else(|| "1920x1080 형식으로 입력하세요".into())
}

fn unpair(name: Option<&str>) -> Result<()> {
    let store = Store::open()?;
    let phones = store.phones()?;
    // 앱을 다시 설치한 폰은 같은 이름으로 여러 번 등록될 수 있어, 이름이 같으면 모두 지움.
    let chosen: Vec<_> = phones.iter().filter(|p| Some(p.name.as_str()) == name).collect();
    if chosen.is_empty() {
        let names: Vec<_> = phones.iter().map(|p| p.name.as_str()).collect();
        return Err(match names.as_slice() {
            [] => "등록한 폰이 없습니다.".into(),
            _ => format!("등록을 해제할 폰의 이름을 적으세요: {}", names.join(", ")).into(),
        });
    }
    for phone in chosen {
        store.forget(phone.id)?;
        eprintln!("{}의 등록을 해제했습니다.", phone.name);
    }
    Ok(())
}

fn devices() -> Result<()> {
    let phones = Store::open()?.phones()?;
    let list = Adb::find().and_then(|adb| adb.devices());
    if phones.is_empty() && list.as_ref().is_ok_and(Vec::is_empty) {
        return Err(Problem::NoDevice.into());
    }
    for p in &phones {
        println!("Wi-Fi\t{}\t등록됨", p.name);
    }
    let list = match list {
        // adb 없이 Wi-Fi만 쓸 수도 있음.
        Err(Problem::AdbMissing) if !phones.is_empty() => return Ok(()),
        other => other?,
    };
    for d in list {
        let state = match &d.state {
            DeviceState::Ready => "사용 가능",
            DeviceState::Unauthorized => "폰에서 허용 필요",
            DeviceState::Offline => "응답 없음",
            DeviceState::NoPermission => "USB 권한 없음",
            DeviceState::Other(s) => s,
        };
        println!("{}\t{}\t{state}", d.serial, d.label());
    }
    Ok(())
}

fn show(o: &Options, view: bool) -> Result<()> {
    let links = o.links()?;
    let link = open(&links, true)?;
    let mut player = view.then(|| Player::open(o.fps, &link.session.phone.name)).transpose()?;
    let mut out: Option<Box<dyn Write + '_>> = match (&mut player, o.out.as_deref()) {
        (Some(p), _) => p.0.stdin.take().map(|s| Box::new(s) as _),
        (None, Some("-")) => Some(Box::new(io::stdout().lock())),
        (None, Some(path)) => Some(Box::new(File::create(path)?)),
        (None, None) => None,
    };
    let deadline = o.deadline();
    let end = receive(&links, link, &Remote::new(o.start()), |event| -> Result<bool> {
        match (event, &mut out) {
            (Event::Linked(link), _) => print_link(link),
            (Event::State(state), _) => print_state(state),
            (Event::Battery(battery), _) => print_battery(battery),
            (Event::Data { bytes, .. }, Some(out)) => match out.write_all(bytes).and_then(|()| out.flush()) {
                // 재생 창을 닫은 경우.
                Err(e) if e.kind() == io::ErrorKind::BrokenPipe => return Ok(false),
                other => other?,
            },
            (Event::Data { .. }, None) | (Event::Lost, _) => {}
            (Event::Tick(session), _) => print_summary(session),
        }
        Ok(!passed(deadline))
    })?;
    match end {
        End::Done => {}
        End::Phone => eprintln!("폰이 연결을 닫았습니다."),
        End::Stopped => eprintln!("폰에서 송출을 중지했습니다."),
    }
    Ok(())
}

fn open(links: &Links, open_app: bool) -> std::result::Result<Link, Trouble> {
    links.open(open_app, |phone| eprintln!("{phone}에서 Clampcam을 여는 중"))
}

/// 문제와 해결 방법.
fn explain(e: &(dyn Error + 'static)) -> String {
    match (e.downcast_ref::<Trouble>(), e.downcast_ref::<Problem>()) {
        (Some(t), _) => t.explain(),
        (_, Some(p)) => format!("{p}\n{}", p.action()),
        _ => e.to_string(),
    }
}

fn print_link(link: &Link) {
    let path = match link.route {
        Route::Cable => "USB로",
        Route::Tether => "USB 테더링으로",
        Route::Wifi => "Wi-Fi로",
    };
    let phone = &link.session.phone;
    eprintln!("{}에 {path} 연결됨 (앱 {})", phone.name, phone.app);
}

fn print_state(s: &State) {
    eprintln!("송출 중: {}×{}, {}fps", s.width, s.height, s.fps);
}

fn print_battery(b: Battery) {
    eprintln!("폰 배터리 {}%{}", b.level, if b.charging { ", 충전 중" } else { "" });
}

fn print_summary(session: &Session) {
    let s = session.summary();
    let ms = |v: Option<f32>| v.map_or("-".into(), |v| format!("{v:.0}ms"));
    eprintln!(
        "{:>6}프레임  {:4.1}fps  {:4.1}Mbps  촬영→PC p50 {} p95 {}  왕복 {}",
        s.frames,
        s.fps,
        s.mbps,
        ms(s.latency_p50_ms),
        ms(s.latency_p95_ms),
        session.rtt_ms().map_or("-".into(), |v| format!("{v:.1}ms")),
    );
}
