//! 폰까지 가는 길을 고르고, 끊기거나 더 나은 길이 생기면 갈아탐.

use std::collections::HashMap;
use std::io;
use std::net::SocketAddr;
use std::sync::mpsc::{channel, sync_channel, Receiver};
use std::sync::{Arc, Mutex, OnceLock};
use std::thread;
use std::time::{Duration, Instant};

use serde::Serialize;

use crate::adb::{Adb, Device, Forward, Problem};
use crate::find::Finder;
use crate::identity::{Id, Phone, Store};
use crate::session::{ConnectError, Path, Pc, Session};
use crate::tether;
use crate::trouble::Trouble;

/// 네트워크에서 폰을 처음 찾는 데 주는 시간. 그 뒤로는 계속 찾고 있으므로 짧게 확인함.
const FIND_FIRST: Duration = Duration::from_secs(4);
const FIND_AGAIN: Duration = Duration::from_secs(1);
/// 테더링으로도 연결할 수 있으면 Wi-Fi보다 먼저 시도하는 시간.
const TETHER_FIRST: Duration = Duration::from_millis(500);
/// 폰이 카메라를 켜 둔 채 기다려 주는 시간.
const TAKEOVER_LIMIT: Duration = Duration::from_secs(3);
/// Wi-Fi로 받는 동안 케이블이나 테더링으로 갈아탈 수 있는지 확인하는 간격.
const CABLE_INTERVAL: Duration = Duration::from_secs(2);
/// 이보다 빨리 답하지 못하는 주소는 다음 차례에 다시 시도함.
const NETWORK_TIMEOUT: Duration = Duration::from_millis(1500);
/// 같은 주소에 다시 접속하기까지의 간격. 앞의 접속을 시작한 때부터 셈.
const RETRY_INTERVAL: Duration = Duration::from_secs(1);

pub struct Link {
    pub session: Session,
    pub route: Route,
    /// 연결하는 동안 유지해야 함.
    _forward: Option<Forward>,
}

/// 영상이 오는 길.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Route {
    /// USB 디버깅.
    Cable,
    /// USB 테더링.
    Tether,
    Wifi,
}

/// 이 PC의 정보. 처음이면 키를 만들어 저장함.
pub fn this_pc(store: &Store) -> io::Result<Pc> {
    Ok(Pc { name: pc_name(), identity: store.identity()? })
}

fn pc_name() -> String {
    ["COMPUTERNAME", "HOSTNAME"]
        .iter()
        .find_map(|k| std::env::var(k).ok())
        .or_else(|| std::fs::read_to_string("/etc/hostname").ok().map(|s| s.trim().to_owned()))
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "PC".into())
}

/// 어떤 길을 쓸지.
#[derive(Debug, Clone)]
pub struct Ways {
    pub usb: bool,
    pub wifi: bool,
    /// 사용할 USB 폰.
    pub serial: Option<String>,
    /// 찾지 않고 바로 접속할 주소 (테스트용).
    pub addr: Option<SocketAddr>,
}

impl Default for Ways {
    fn default() -> Ways {
        Ways { usb: true, wifi: true, serial: None, addr: None }
    }
}

/// 쓸 수 있는 길을 모두 알고 있음.
pub struct Links {
    pc: Arc<Pc>,
    store: Store,
    /// 등록한 폰이 있을 때만 찾음.
    finder: OnceLock<(Option<Finder>, Instant)>,
    ways: Ways,
    typed: Mutex<Option<SocketAddr>>,
    /// USB 폰이 여러 대일 때 화면에서 고른 것.
    picked: Mutex<Option<String>>,
}

/// 케이블이 꽂히기를 기다림. 버리면 멈춤.
pub(crate) struct CableWatch {
    found: Receiver<Link>,
    _alive: Arc<()>,
}

impl CableWatch {
    pub fn take(&self) -> Option<Link> {
        self.found.try_recv().ok()
    }
}

impl Links {
    pub fn new(store: Store, pc: Arc<Pc>, ways: Ways) -> Result<Links, Trouble> {
        let ways = Ways {
            usb: ways.usb && ways.addr.is_none(),
            wifi: ways.wifi && ways.serial.is_none() && ways.addr.is_none(),
            ..ways
        };
        let links = Links { pc, store, finder: OnceLock::new(), ways, typed: Mutex::default(), picked: Mutex::default() };
        if links.ways.wifi && links.registered()? {
            links.finder();
        } else if links.ways.wifi && !links.ways.usb {
            return Err(Trouble::NoneRegistered);
        }
        Ok(links)
    }

    /// 폰을 자동으로 찾지 못할 때 사용자가 적은 주소. 등록한 폰인지는 접속할 때 확인함.
    pub fn try_address(&self, addr: Option<SocketAddr>) {
        *self.typed.lock().unwrap() = addr;
    }

    /// USB 폰이 여러 대면 이 폰을 씀. 뽑으면 남은 폰을 씀.
    pub fn pick(&self, serial: String) {
        *self.picked.lock().unwrap() = Some(serial);
    }

    fn serial(&self) -> Option<String> {
        self.ways.serial.clone().or_else(|| self.picked.lock().unwrap().clone())
    }

    fn registered(&self) -> io::Result<bool> {
        Ok(!self.store.phones()?.is_empty())
    }

    /// 찾기를 시작하지 못해도 마지막으로 쓴 주소로는 연결할 수 있음.
    fn finder(&self) -> &(Option<Finder>, Instant) {
        self.finder.get_or_init(|| (Finder::start().ok(), Instant::now()))
    }

    /// `open_app`이면 폰에서 앱이 닫혀 있을 때 직접 열고, 그 전에 `opening`으로 폰의 이름을 알림.
    pub fn open(&self, open_app: bool, opening: impl FnOnce(&str)) -> Result<Link, Trouble> {
        if let Some(addr) = self.ways.addr {
            return Ok(Link { session: connect_cable(&self.pc, addr)?, route: Route::Cable, _forward: None });
        }
        // 다른 곳에서 방금 등록했을 수 있으므로 매번 확인.
        let wifi = self.ways.wifi && self.registered()?;
        let usb = match self.ways.usb.then(|| self.open_usb(open_app, opening)) {
            Some(Ok(link)) => return Ok(link),
            Some(Err(e)) => Some(e),
            None => None,
        };
        let no_cable = matches!(usb, Some(Trouble::Adb(Problem::NoDevice | Problem::AdbMissing)));
        match usb {
            Some(Trouble::Adb(p)) if !wifi && no_cable && self.ways.wifi => Err(Trouble::NoPhone(p)),
            Some(e) if !wifi => Err(e),
            // 케이블을 꽂지 않은 것은 문제가 아니므로 Wi-Fi 쪽 문제만 알림.
            Some(e) if !no_cable => self.open_wifi(None, FIND_AGAIN).map_err(|w| Trouble::Both(e.into(), w.into())),
            _ => self.open_wifi(None, FIND_FIRST.saturating_sub(self.finder().1.elapsed()).max(FIND_AGAIN)),
        }
    }

    /// 쓰던 폰에 다른 길로 다시 연결. 없으면 `None`.
    pub(crate) fn reopen(&self, lost: &Link) -> Option<Link> {
        if self.ways.addr.is_some() {
            return None;
        }
        let id = lost.session.phone.id?;
        let cable = || self.ways.usb.then(|| cable_to(&self.pc, self.serial().as_deref(), id)).flatten();
        let network = || self.ways.wifi.then(|| self.open_wifi(Some(id), TAKEOVER_LIMIT).ok()).flatten();
        match lost.route {
            Route::Cable => network(),
            Route::Tether => cable().or_else(network),
            Route::Wifi => cable().or_else(|| self.ways.usb.then(|| tether_to(&self.pc, id)).flatten()),
        }
    }

    /// Wi-Fi로 받는 동안 같은 폰이 케이블이나 테더링으로 연결되면 알려 줌.
    pub(crate) fn watch_cable(&self, current: &Link) -> Option<CableWatch> {
        let id = current.session.phone.id.filter(|_| self.ways.usb && current.route == Route::Wifi)?;
        let (tx, found) = sync_channel(1);
        let (pc, serial) = (self.pc.clone(), self.serial());
        let alive = Arc::new(());
        let watched = Arc::downgrade(&alive);
        thread::spawn(move || loop {
            thread::sleep(CABLE_INTERVAL);
            if watched.strong_count() == 0 {
                return;
            }
            if let Some(link) = cable_to(&pc, serial.as_deref(), id).or_else(|| tether_to(&pc, id)) {
                let _ = tx.send(link);
                return;
            }
        });
        Some(CableWatch { found, _alive: alive })
    }

    fn open_usb(&self, open_app: bool, opening: impl FnOnce(&str)) -> Result<Link, Trouble> {
        let adb = Adb::find()?;
        let device = choose(&adb, self.serial().as_deref(), self.ways.serial.is_some())?;
        let forward = adb.forward(&device.serial)?;
        let connect = || connect_cable(&self.pc, forward.addr());
        let session = match connect() {
            Err(ConnectError::AppNotOpen) if open_app => {
                opening(device.label());
                adb.open_app(&device)?;
                let until = Instant::now() + Duration::from_secs(8);
                loop {
                    match connect() {
                        Err(ConnectError::AppNotOpen) if Instant::now() < until => {
                            thread::sleep(Duration::from_millis(250))
                        }
                        other => break other?,
                    }
                }
            }
            other => other?,
        };
        Ok(Link { session, route: Route::Cable, _forward: Some(forward) })
    }

    /// `only`가 있으면 그 폰만 찾음.
    fn open_wifi(&self, only: Option<Id>, limit: Duration) -> Result<Link, Trouble> {
        let phones: Vec<_> = self.store.phones()?.into_iter().filter(|p| only.is_none_or(|id| p.id == id)).collect();
        let start = Instant::now();
        let until = start + limit;
        let tethered = tether::phones();
        // 폰이 닿지 않는 주소도 함께 알릴 수 있으므로, 모든 주소에 동시에 접속하고 먼저 된 것을 씀.
        let (tx, results) = channel();
        // 접속하는 중이면 None, 끝났으면 다시 시도할 시각.
        let mut tried: HashMap<(Id, SocketAddr), Option<Instant>> = HashMap::new();
        let mut problem = None;
        loop {
            for phone in &phones {
                // 끊긴 연결을 잇는 중이면 빨리 되는 쪽을 씀.
                let others = tethered.is_empty() || only.is_some() || start.elapsed() > TETHER_FIRST;
                let addrs = if others { self.addresses(phone) } else { Vec::new() };
                for addr in tethered.iter().copied().chain(addrs) {
                    let key = (phone.id, addr);
                    // 앱을 막 연 폰일 수 있으므로 거부한 주소도 잠시 뒤에 다시 시도함.
                    if tried.get(&key).is_some_and(|again| again.is_none_or(|again| Instant::now() < again)) {
                        continue;
                    }
                    tried.insert(key, None);
                    let (tx, pc, phone) = (tx.clone(), self.pc.clone(), phone.clone());
                    let again = Instant::now() + RETRY_INTERVAL;
                    thread::spawn(move || {
                        let result = Session::connect(Path::Network(addr, phone.id), &pc, NETWORK_TIMEOUT);
                        let _ = tx.send((phone, addr, again, result));
                    });
                }
            }
            if let Ok((phone, addr, again, result)) = results.recv_timeout(Duration::from_millis(50)) {
                tried.insert((phone.id, addr), Some(again));
                match result {
                    Ok(session) => {
                        let name = session.phone.name.clone();
                        let tether = tethered.contains(&addr);
                        // 테더링 주소는 다음에 Wi-Fi로 찾을 때 쓸모가 없음.
                        let addr = if tether { phone.addr } else { Some(addr) };
                        self.store.remember(Phone { id: phone.id, name, addr })?;
                        let route = if tether { Route::Tether } else { Route::Wifi };
                        return Ok(Link { session, route, _forward: None });
                    }
                    // 예전 주소를 다른 기기가 쓰고 있을 수 있음.
                    Err(ConnectError::WrongPhone) => {}
                    // 등록한 다른 폰이거나, 폰이 아닌 USB 장치일 수 있음.
                    Err(_) if tethered.contains(&addr) => {}
                    Err(error) => {
                        // 기다려도 나아지지 않는 문제. 다른 폰이 있으면 그 폰은 될 수 있음.
                        let settled = matches!(
                            error,
                            ConnectError::NotRegistered | ConnectError::Busy | ConnectError::VersionMismatch { .. }
                        );
                        let found = Trouble::Phone { name: phone.name, error };
                        if settled && phones.len() == 1 {
                            return Err(found);
                        }
                        problem = Some(found);
                    }
                }
                continue;
            }
            // 이미 시작한 접속은 결과를 기다림.
            let waiting = tried.values().any(Option::is_none);
            if Instant::now() >= until + if waiting { NETWORK_TIMEOUT } else { Duration::ZERO } {
                let names = || phones.iter().map(|p| p.name.clone()).collect();
                return Err(problem.unwrap_or_else(|| Trouble::NotFound { phones: names() }));
            }
        }
    }

    /// 사용자가 적은 주소, 지금 찾은 주소, 마지막으로 쓴 주소.
    fn addresses(&self, phone: &Phone) -> Vec<SocketAddr> {
        let found = self.finder().0.as_ref().map(Finder::phones).unwrap_or_default();
        let mut addrs: Vec<_> = self.typed.lock().unwrap().into_iter().collect();
        addrs.extend(found.into_iter().filter(|f| f.may_be(phone.id)).flat_map(|f| f.addrs));
        addrs.extend(phone.addr);
        addrs.dedup();
        addrs
    }
}

fn connect_cable(pc: &Pc, addr: SocketAddr) -> Result<Session, ConnectError> {
    Session::connect(Path::Cable(addr), pc, Duration::from_secs(3))
}

/// `must`가 아니면 그 폰이 없을 때 남은 폰을 씀.
fn choose(adb: &Adb, serial: Option<&str>, must: bool) -> Result<Device, Problem> {
    match adb.choose(serial) {
        Err(Problem::NotFound { .. }) if !must => adb.choose(None),
        other => other,
    }
}

/// 케이블로 연결된 폰이 `id`일 때만 연결.
fn cable_to(pc: &Pc, serial: Option<&str>, id: Id) -> Option<Link> {
    let adb = Adb::find().ok()?;
    let device = choose(&adb, serial, false).ok()?;
    let forward = adb.forward(&device.serial).ok()?;
    let session = connect_cable(pc, forward.addr()).ok()?;
    (session.phone.id == Some(id)).then_some(Link { session, route: Route::Cable, _forward: Some(forward) })
}

/// 테더링으로 연결된 폰이 `id`일 때만 연결.
fn tether_to(pc: &Pc, id: Id) -> Option<Link> {
    let connect = |addr| Session::connect(Path::Network(addr, id), pc, NETWORK_TIMEOUT).ok();
    let session = tether::phones().into_iter().find_map(connect)?;
    Some(Link { session, route: Route::Tether, _forward: None })
}
