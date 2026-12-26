//! 폰까지 가는 길을 고르고, 끊기거나 더 나은 길이 생기면 갈아탐.

use std::collections::HashMap;
use std::net::SocketAddr;
use std::sync::mpsc::{channel, sync_channel, Receiver};
use std::sync::{Arc, OnceLock};
use std::thread;
use std::time::{Duration, Instant};

use clampcam_core::adb::{Adb, Device, Forward, Problem};
use clampcam_core::find::Finder;
use clampcam_core::identity::{Id, Phone, Store};
use clampcam_core::session::{ConnectError, Path, Pc, Session};

use crate::{Fatal, Options, Result};

/// 네트워크에서 폰을 처음 찾는 데 주는 시간. 그 뒤로는 계속 찾고 있으므로 짧게 확인함.
const FIND_FIRST: Duration = Duration::from_secs(4);
const FIND_AGAIN: Duration = Duration::from_secs(1);
/// 폰이 카메라를 켜 둔 채 기다려 주는 시간.
const TAKEOVER_LIMIT: Duration = Duration::from_secs(3);
/// Wi-Fi로 받는 동안 케이블이 꽂혔는지 확인하는 간격.
const CABLE_INTERVAL: Duration = Duration::from_secs(2);
/// 이보다 빨리 답하지 못하는 주소는 다음 차례에 다시 시도함.
const NETWORK_TIMEOUT: Duration = Duration::from_millis(1500);

pub struct Link {
    pub session: Session,
    /// 연결하는 동안 유지해야 함.
    _forward: Option<Forward>,
}

impl Link {
    pub fn wireless(&self) -> bool {
        matches!(self.session.path, Path::Network(..))
    }

    pub fn announce(&self) {
        let path = if self.wireless() { "Wi-Fi" } else { "USB" };
        let phone = &self.session.phone;
        eprintln!("{}에 {path}로 연결됨 (앱 {})", phone.name, phone.app);
    }
}

pub fn pc() -> Result<(Store, Pc)> {
    let store = Store::open()?;
    let identity = store.identity()?;
    Ok((store, Pc { name: pc_name(), identity }))
}

fn pc_name() -> String {
    ["COMPUTERNAME", "HOSTNAME"]
        .iter()
        .find_map(|k| std::env::var(k).ok())
        .or_else(|| std::fs::read_to_string("/etc/hostname").ok().map(|s| s.trim().to_owned()))
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "PC".into())
}

/// 쓸 수 있는 길을 모두 알고 있음.
pub struct Links {
    pc: Arc<Pc>,
    store: Store,
    /// 등록한 폰이 있을 때만 찾음.
    finder: OnceLock<(Option<Finder>, Instant)>,
    serial: Option<String>,
    addr: Option<SocketAddr>,
    usb: bool,
    wifi: bool,
}

/// 케이블이 꽂히기를 기다림. 버리면 멈춤.
pub struct CableWatch {
    found: Receiver<Link>,
    _alive: Arc<()>,
}

impl CableWatch {
    pub fn take(&self) -> Option<Link> {
        self.found.try_recv().ok()
    }
}

impl Links {
    pub fn new(o: &Options) -> Result<Links> {
        let (store, pc) = pc()?;
        let links = Links {
            pc: Arc::new(pc),
            store,
            finder: OnceLock::new(),
            serial: o.serial.clone(),
            addr: o.addr,
            usb: !o.wifi && o.addr.is_none(),
            wifi: !o.usb && o.serial.is_none() && o.addr.is_none(),
        };
        if o.wifi && !links.registered()? {
            return Err(Fatal("등록한 폰이 없습니다.\n먼저 clampcam pair를 실행하세요.".into()).into());
        }
        if links.wifi && links.registered()? {
            links.finder();
        }
        Ok(links)
    }

    fn registered(&self) -> Result<bool> {
        Ok(!self.store.phones()?.is_empty())
    }

    /// 찾기를 시작하지 못해도 마지막으로 쓴 주소로는 연결할 수 있음.
    fn finder(&self) -> &(Option<Finder>, Instant) {
        self.finder.get_or_init(|| (Finder::start().ok(), Instant::now()))
    }

    /// `open_app`이면 폰에서 앱이 닫혀 있을 때 직접 엶.
    pub fn open(&self, open_app: bool) -> Result<Link> {
        let link = match self.addr {
            Some(addr) => Link { session: self.cable(addr)?, _forward: None },
            None => self.choose(open_app)?,
        };
        link.announce();
        Ok(link)
    }

    fn choose(&self, open_app: bool) -> Result<Link> {
        // 다른 터미널에서 방금 등록했을 수 있으므로 매번 확인.
        let wifi = self.wifi && self.registered()?;
        let problem = match self.usb.then(|| self.open_usb(open_app)) {
            Some(Ok(link)) => return Ok(link),
            Some(Err(e)) => Some(e),
            None => None,
        };
        let no_cable = matches!(
            problem.as_ref().and_then(|e| e.downcast_ref()),
            Some(Problem::NoDevice | Problem::AdbMissing)
        );
        match problem {
            Some(e) if !wifi && no_cable && self.wifi => {
                Err(format!("{}\n케이블 없이 쓰려면 clampcam pair를 실행하세요.", explain(&*e)).into())
            }
            Some(e) if !wifi => Err(e),
            // 케이블을 꽂지 않은 것은 문제가 아니므로 Wi-Fi 쪽 문제만 알림.
            Some(e) if !no_cable => {
                self.open_wifi(None, FIND_AGAIN).map_err(|w| format!("USB: {}\nWi-Fi: {w}", explain(&*e)).into())
            }
            _ => self.open_wifi(None, FIND_FIRST.saturating_sub(self.finder().1.elapsed()).max(FIND_AGAIN)),
        }
    }

    /// 쓰던 폰에 다른 길로 다시 연결. 없으면 `None`.
    pub fn reopen(&self, lost: &Session) -> Option<Link> {
        if self.addr.is_some() {
            return None;
        }
        let id = lost.phone.id?;
        let link = match lost.path {
            Path::Cable(_) if self.wifi => self.open_wifi(Some(id), TAKEOVER_LIMIT).ok()?,
            Path::Network(..) if self.usb => cable_to(&self.pc, self.serial.as_deref(), id)?,
            _ => return None,
        };
        link.announce();
        Some(link)
    }

    /// Wi-Fi로 받는 동안 같은 폰이 케이블로 연결되면 알려 줌.
    pub fn watch_cable(&self, current: &Link) -> Option<CableWatch> {
        let id = current.session.phone.id.filter(|_| self.usb && current.wireless())?;
        let (tx, found) = sync_channel(1);
        let (pc, serial) = (self.pc.clone(), self.serial.clone());
        let alive = Arc::new(());
        let watched = Arc::downgrade(&alive);
        thread::spawn(move || loop {
            thread::sleep(CABLE_INTERVAL);
            if watched.strong_count() == 0 {
                return;
            }
            if let Some(link) = cable_to(&pc, serial.as_deref(), id) {
                let _ = tx.send(link);
                return;
            }
        });
        Some(CableWatch { found, _alive: alive })
    }

    fn cable(&self, addr: SocketAddr) -> std::result::Result<Session, ConnectError> {
        connect_cable(&self.pc, addr)
    }

    fn open_usb(&self, open_app: bool) -> Result<Link> {
        let adb = Adb::find()?;
        let Device { serial, model, .. } = adb.choose(self.serial.as_deref())?;
        let forward = adb.forward(&serial)?;
        let session = match self.cable(forward.addr()) {
            Err(ConnectError::AppNotOpen) if open_app => {
                eprintln!("{}에서 Clampcam을 여는 중", model.as_deref().unwrap_or(&serial));
                adb.open_app(&serial)?;
                let until = Instant::now() + Duration::from_secs(8);
                loop {
                    match self.cable(forward.addr()) {
                        Err(ConnectError::AppNotOpen) if Instant::now() < until => {
                            thread::sleep(Duration::from_millis(250))
                        }
                        other => break other?,
                    }
                }
            }
            other => other?,
        };
        Ok(Link { session, _forward: Some(forward) })
    }

    /// `only`가 있으면 그 폰만 찾음.
    fn open_wifi(&self, only: Option<Id>, limit: Duration) -> Result<Link> {
        let phones: Vec<_> = self.store.phones()?.into_iter().filter(|p| only.is_none_or(|id| p.id == id)).collect();
        let until = Instant::now() + limit;
        // 폰이 닿지 않는 주소도 함께 알릴 수 있으므로, 모든 주소에 동시에 접속하고 먼저 된 것을 씀.
        let (tx, results) = channel();
        // 접속하는 중이면 None, 끝났으면 끝난 시각.
        let mut tried: HashMap<SocketAddr, Option<Instant>> = HashMap::new();
        let mut problem = None;
        loop {
            for phone in &phones {
                for addr in self.addresses(phone) {
                    // 앱을 막 연 폰일 수 있으므로 거부한 주소도 잠시 뒤에 다시 시도함.
                    if tried.get(&addr).is_some_and(|at| at.is_none_or(|at| at.elapsed() < Duration::from_secs(1))) {
                        continue;
                    }
                    tried.insert(addr, None);
                    let (tx, pc, phone) = (tx.clone(), self.pc.clone(), phone.clone());
                    thread::spawn(move || {
                        let result = Session::connect(Path::Network(addr, phone.id), &pc, NETWORK_TIMEOUT);
                        let _ = tx.send((phone, addr, result));
                    });
                }
            }
            if let Ok((phone, addr, result)) = results.recv_timeout(Duration::from_millis(50)) {
                tried.insert(addr, Some(Instant::now()));
                match result {
                    Ok(session) => {
                        let name = session.phone.name.clone();
                        self.store.remember(Phone { id: phone.id, name, addr: Some(addr) })?;
                        return Ok(Link { session, _forward: None });
                    }
                    // 기다려도 나아지지 않는 문제.
                    Err(e @ (ConnectError::NotRegistered | ConnectError::Busy | ConnectError::VersionMismatch { .. })) => {
                        return Err(describe(&e, &phone.name).into())
                    }
                    // 예전 주소를 다른 기기가 쓰고 있을 수 있음.
                    Err(ConnectError::WrongPhone) => {}
                    Err(e) => problem = Some(describe(&e, &phone.name)),
                }
                continue;
            }
            // 이미 시작한 접속은 결과를 기다림.
            let waiting = tried.values().any(Option::is_none);
            if Instant::now() >= until + if waiting { NETWORK_TIMEOUT } else { Duration::ZERO } {
                let names: Vec<_> = phones.iter().map(|p| p.name.as_str()).collect();
                return Err(problem
                    .unwrap_or_else(|| {
                        format!(
                            "Wi-Fi에서 {}을(를) 찾지 못했습니다.\n\
                             폰에서 Clampcam을 열고, 폰과 PC가 같은 네트워크에 있는지 확인하세요. \
                             케이블로 연결해도 됩니다.",
                            names.join(", ")
                        )
                    })
                    .into());
            }
        }
    }

    /// 지금 찾은 주소부터. 찾지 못했으면 마지막으로 쓴 주소.
    fn addresses(&self, phone: &Phone) -> Vec<SocketAddr> {
        let found = self.finder().0.as_ref().map(Finder::phones).unwrap_or_default();
        let mut addrs: Vec<_> = found.into_iter().filter(|f| f.may_be(phone.id)).flat_map(|f| f.addrs).collect();
        addrs.extend(phone.addr);
        addrs.dedup();
        addrs
    }
}

fn describe(e: &ConnectError, phone: &str) -> String {
    let action = match e {
        ConnectError::NotRegistered => "clampcam pair를 실행해 다시 등록하세요.",
        ConnectError::Busy => "그 PC에서 Clampcam을 끝내세요.",
        ConnectError::AppNotOpen | ConnectError::NoAnswer | ConnectError::Io(_) => {
            "폰에서 Clampcam을 열고, 폰과 PC가 같은 네트워크에 있는지 확인하세요."
        }
        _ => return format!("{phone}: {e}"),
    };
    format!("{phone}: {e}\n{action}")
}

/// 문제와 해결 방법.
pub fn explain(e: &(dyn std::error::Error + 'static)) -> String {
    match e.downcast_ref::<Problem>() {
        Some(p) => format!("{p}\n{}", p.action()),
        None => e.to_string(),
    }
}

fn connect_cable(pc: &Pc, addr: SocketAddr) -> std::result::Result<Session, ConnectError> {
    Session::connect(Path::Cable(addr), pc, Duration::from_secs(3))
}

/// 케이블로 연결된 폰이 `id`일 때만 연결.
fn cable_to(pc: &Pc, serial: Option<&str>, id: Id) -> Option<Link> {
    let adb = Adb::find().ok()?;
    let device = adb.choose(serial).ok()?;
    let forward = adb.forward(&device.serial).ok()?;
    let session = connect_cable(pc, forward.addr()).ok()?;
    (session.phone.id == Some(id)).then_some(Link { session, _forward: Some(forward) })
}
