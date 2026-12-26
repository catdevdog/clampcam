//! 같은 네트워크에서 Clampcam이 열린 폰을 찾음 (mDNS, DNS-SD).

use std::collections::HashMap;
use std::io;
use std::net::{IpAddr, SocketAddr};
use std::sync::Mutex;

use crate::identity::Id;

#[cfg(not(windows))]
#[path = "find_mdns.rs"]
mod imp;
#[cfg(windows)]
#[path = "find_windows.rs"]
mod imp;

/// 네트워크에서 찾은 폰. 누구나 흉내 낼 수 있으므로, 맞는 폰인지는 접속해서 확인해야 함.
#[derive(Debug, Clone, PartialEq)]
pub struct Found {
    id: String,
    /// 폰이 읽은 QR 코드의 값.
    pub pair: Option<String>,
    pub addrs: Vec<SocketAddr>,
}

impl Found {
    fn new(property: impl Fn(&str) -> Option<String>, addrs: impl IntoIterator<Item = IpAddr>, port: u16) -> Found {
        // 링크 로컬 IPv6 주소는 어느 네트워크 장치로 나갈지 알아야 접속할 수 있어 제외.
        let usable = |a: &IpAddr| matches!(a, IpAddr::V6(v6) if v6.segments()[0] & 0xffc0 != 0xfe80) || a.is_ipv4();
        let mut addrs: Vec<_> = addrs.into_iter().filter(usable).map(|a| SocketAddr::new(a, port)).collect();
        addrs.sort_by_key(|a| (a.is_ipv6(), *a));
        addrs.dedup();
        Found { id: property("id").unwrap_or_default(), pair: property("pair"), addrs }
    }

    /// 폰은 지문의 앞부분만 알림.
    pub fn may_be(&self, id: Id) -> bool {
        self.id.len() >= 16 && id.to_string().starts_with(&self.id)
    }
}

/// 이름별로 찾은 폰.
type Phones = Mutex<HashMap<String, Found>>;

/// 만들어 둔 동안 계속 찾음.
pub struct Finder(imp::Finder);

impl Finder {
    pub fn start() -> io::Result<Finder> {
        imp::Finder::start().map(Finder)
    }

    pub fn phones(&self) -> Vec<Found> {
        self.0.phones().lock().unwrap().values().cloned().collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_only_addresses_that_can_be_dialed() {
        let addrs = ["fe80::1", "2001:db8::1", "192.168.0.5", "192.168.0.5"].map(|a| a.parse().unwrap());
        let id = Id([0xab; 32]);
        let found = Found::new(|k| (k == "id").then(|| "ab".repeat(8)), addrs, 9);
        assert_eq!(found.addrs, ["192.168.0.5:9", "[2001:db8::1]:9"].map(|a| a.parse().unwrap()));
        assert_eq!(found.pair, None);
        assert!(found.may_be(id));
        assert!(!found.may_be(Id([0xac; 32])));
        // 값이 없는 폰이 모든 폰과 맞는 것으로 되지 않아야 함.
        assert!(!Found::new(|_| None, [], 9).may_be(id));
    }
}
