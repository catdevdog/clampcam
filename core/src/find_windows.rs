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
        InterfaceIndex: std::env::var("CLAMPCAM_IF").ok().and_then(|s| s.parse().ok()).unwrap_or(0),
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

unsafe extern "system" fn found(status: u32, _: *const c_void, records: *const DNS_RECORDW) {
    let mut names = Vec::new();
    if std::env::var_os("CLAMPCAM_TRACE").is_some() {
        eprintln!("TRACE browse {status} {}", records.is_null());
    }
    let mut next = records;
    while let Some(record) = next.as_ref() {
        if std::env::var_os("CLAMPCAM_TRACE").is_some() {
            eprintln!("  TRACE type {} ttl {} name {:?}", record.wType, record.dwTtl, record.pName.0);
        }
        if record.wType == DNS_TYPE_PTR.0 {
            names.extend(record.Data.PTR.pNameHost.to_string().ok());
        }
        next = record.pNext;
    }
    if !records.is_null() {
        DnsFree(Some(records.cast()), DnsFreeRecordList);
    }
    names.into_iter().for_each(look_up);
}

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
    let r = unsafe { DnsServiceResolve(&request, &mut lookup.cancel.lock().unwrap().0) };
    if std::env::var_os("CLAMPCAM_TRACE").is_some() {
        eprintln!("  TRACE resolve start {r} {}", lookup.key);
    }
    if r != DNS_REQUEST_PENDING {
        lookup.busy.store(false, Ordering::Release);
    }
}

unsafe extern "system" fn resolved(status: u32, context: *const c_void, instance: *const DNS_SERVICE_INSTANCE) {
    let lookup = &*context.cast::<Lookup>();
    if std::env::var_os("CLAMPCAM_TRACE").is_some() {
        eprintln!("TRACE resolve {status} {} {}", lookup.key, instance.is_null());
    }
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

