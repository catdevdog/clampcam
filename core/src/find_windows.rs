use std::collections::HashMap;
use std::ffi::c_void;
use std::io;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};
use std::thread;
use std::time::Duration;

use windows::core::{w, PWSTR};
use windows::Win32::Foundation::DNS_REQUEST_PENDING;
use windows::Win32::NetworkManagement::Dns::*;

use super::{Found, Phones};

/// 이 간격으로 다시 찾음. 폰의 주소가 바뀌어도 알 수 있음.
const REFRESH: Duration = Duration::from_secs(10);

/// OS가 언제 다시 부를지 모르므로 프로그램이 끝날 때까지 유지함.
#[derive(Default)]
struct Shared {
    phones: Phones,
    /// 이름별로 하나씩만 두고 다시 씀.
    lookups: Mutex<HashMap<String, &'static Lookup>>,
}

/// 이름 하나의 주소를 묻는 요청.
struct Lookup {
    key: String,
    name: Vec<u16>,
    busy: AtomicBool,
    cancel: Mutex<Cancel>,
}

struct Cancel(DNS_SERVICE_CANCEL);
// 값은 OS에 넘기기만 함.
unsafe impl Send for Cancel {}

static SHARED: OnceLock<Shared> = OnceLock::new();

fn shared() -> &'static Shared {
    SHARED.get_or_init(Shared::default)
}

pub struct Finder;

impl Finder {
    pub fn start() -> io::Result<Finder> {
        static STARTED: AtomicBool = AtomicBool::new(false);
        if !STARTED.swap(true, Ordering::Relaxed) {
            thread::spawn(browse);
        }
        Ok(Finder)
    }

    pub fn phones(&self) -> &Phones {
        &shared().phones
    }
}

fn browse() {
    let request = DNS_SERVICE_BROWSE_REQUEST {
        Version: DNS_QUERY_REQUEST_VERSION1.0,
        QueryName: w!("_clampcam._tcp.local"),
        Anonymous: DNS_SERVICE_BROWSE_REQUEST_0 { pBrowseCallback: Some(found) },
        ..Default::default()
    };
    // 취소한 뒤에도 마지막으로 한 번 더 불리므로 같은 자리를 계속 씀.
    let mut cancel = DNS_SERVICE_CANCEL::default();
    loop {
        // SAFETY: request와 cancel은 이 스레드가 끝나지 않으므로 계속 유효함.
        let started = unsafe { DnsServiceBrowse(&request, &mut cancel) } == DNS_REQUEST_PENDING;
        thread::sleep(REFRESH);
        if started {
            unsafe { DnsServiceBrowseCancel(&cancel) };
        }
    }
}

/// 응답 하나에 담긴 값.
#[derive(Default)]
struct Answer {
    /// 폰의 이름과, 사라졌다고 알리는 응답인지.
    names: Vec<(String, bool)>,
    /// 이름별 호스트와 포트.
    hosts: HashMap<String, (String, u16)>,
    texts: HashMap<String, Vec<String>>,
    addrs: Vec<(String, IpAddr)>,
}

impl Answer {
    /// # Safety
    /// `next`는 null이거나 OS가 만든 목록이어야 함.
    unsafe fn read(mut next: *const DNS_RECORDW) -> Answer {
        let mut answer = Answer::default();
        // 이름은 대소문자를 구분하지 않음.
        let text = |p: PWSTR| if p.is_null() { None } else { p.to_string().ok() };
        while let Some(record) = next.as_ref() {
            next = record.pNext;
            let Some(owner) = text(record.pName).map(|n| n.to_lowercase()) else { continue };
            let data = &record.Data;
            match record.wType {
                t if t == DNS_TYPE_PTR.0 => {
                    answer.names.extend(text(data.PTR.pNameHost).map(|name| (name, record.dwTtl == 0)))
                }
                t if t == DNS_TYPE_SRV.0 => {
                    if let Some(host) = text(data.SRV.pNameTarget) {
                        answer.hosts.insert(owner, (host.to_lowercase(), data.SRV.wPort));
                    }
                }
                t if t == DNS_TYPE_TEXT.0 => {
                    let first = (&raw const data.TXT.pStringArray).cast::<PWSTR>();
                    let lines = (0..data.TXT.dwStringCount as usize).filter_map(|i| text(first.add(i).read_unaligned()));
                    answer.texts.insert(owner, lines.collect());
                }
                t if t == DNS_TYPE_A.0 => {
                    answer.addrs.push((owner, Ipv4Addr::from(data.A.IpAddress.to_ne_bytes()).into()))
                }
                t if t == DNS_TYPE_AAAA.0 => {
                    answer.addrs.push((owner, Ipv6Addr::from(data.AAAA.Ip6Address.IP6Byte).into()))
                }
                _ => {}
            }
        }
        answer
    }

    /// 접속할 수 있을 만큼 값이 모두 있으면 폰.
    fn phone(&self, name: &str) -> Option<Found> {
        let name = name.to_lowercase();
        let (host, port) = self.hosts.get(&name)?;
        let lines = self.texts.get(&name)?;
        let property = |key: &str| {
            lines.iter().find_map(|l| l.split_once('=').filter(|(k, _)| k.eq_ignore_ascii_case(key)).map(|(_, v)| v.to_owned()))
        };
        let addrs = self.addrs.iter().filter(|(owner, _)| owner == host).map(|(_, a)| *a);
        Some(Found::new(property, addrs, *port)).filter(|f| !f.addrs.is_empty())
    }
}

unsafe extern "system" fn found(_: u32, _: *const c_void, records: *const DNS_RECORDW) {
    let answer = Answer::read(records);
    if !records.is_null() {
        DnsFree(Some(records.cast()), DnsFreeRecordList);
    }
    for (name, gone) in &answer.names {
        if *gone {
            shared().phones.lock().unwrap().remove(name);
        } else if let Some(phone) = answer.phone(name) {
            shared().phones.lock().unwrap().insert(name.clone(), phone);
        } else {
            look_up(name.clone());
        }
    }
}

/// 폰이 주소를 함께 알리지 않았을 때만 따로 물음. Windows Server 2025에서는 답이 오지 않은 적이 있음.
fn look_up(key: String) {
    let lookup = *shared().lookups.lock().unwrap().entry(key.clone()).or_insert_with(|| {
        let name = key.encode_utf16().chain([0]).collect();
        Box::leak(Box::new(Lookup { key, name, busy: AtomicBool::new(false), cancel: Mutex::new(Cancel(Default::default())) }))
    });
    if lookup.busy.swap(true, Ordering::AcqRel) {
        return;
    }
    let request = DNS_SERVICE_RESOLVE_REQUEST {
        Version: DNS_QUERY_REQUEST_VERSION1.0,
        InterfaceIndex: 0,
        QueryName: PWSTR(lookup.name.as_ptr().cast_mut()),
        pResolveCompletionCallback: Some(resolved),
        pQueryContext: (lookup as *const Lookup).cast_mut().cast(),
    };
    // SAFETY: lookup은 해제하지 않으므로 이름, 취소 자리, 문맥이 모두 계속 유효함.
    if unsafe { DnsServiceResolve(&request, &mut lookup.cancel.lock().unwrap().0) } != DNS_REQUEST_PENDING {
        lookup.busy.store(false, Ordering::Release);
    }
}

unsafe extern "system" fn resolved(_: u32, context: *const c_void, instance: *const DNS_SERVICE_INSTANCE) {
    let lookup = &*context.cast::<Lookup>();
    if let Some(i) = instance.as_ref() {
        let property = |key: &str| {
            (0..i.dwPropertyCount as usize)
                .find(|n| (*i.keys.add(*n)).to_string().is_ok_and(|k| k.eq_ignore_ascii_case(key)))
                .and_then(|n| {
                    let value = *i.values.add(n);
                    (!value.is_null()).then(|| value.to_string().ok()).flatten()
                })
        };
        let v4 = i.ip4Address.as_ref().map(|a| IpAddr::V4(Ipv4Addr::from(a.to_ne_bytes())));
        let v6 = i.ip6Address.as_ref().map(|a| IpAddr::V6(Ipv6Addr::from(a.IP6Byte)));
        let found = Found::new(property, v4.into_iter().chain(v6), i.wPort);
        shared().phones.lock().unwrap().insert(lookup.key.clone(), found);
        DnsServiceFreeInstance(instance);
    }
    lookup.busy.store(false, Ordering::Release);
}

