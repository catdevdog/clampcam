//! USB 테더링을 켠 폰의 주소를 찾음. 테더링에서는 폰이 PC의 공유기 역할을 하므로 게이트웨이가 곧 폰.

use std::net::{IpAddr, Ipv4Addr, SocketAddr, UdpSocket};

use crate::WIFI_PORT;

/// 폰일 수 있는 주소. 등록한 폰이 맞는지는 접속할 때 확인함.
pub fn phones() -> Vec<SocketAddr> {
    // 시험에서 테더링을 흉내 낼 때 씀.
    if let Ok(fake) = std::env::var("CLAMPCAM_TETHER") {
        return fake.split(',').filter_map(|a| a.parse().ok()).collect();
    }
    gateways().into_iter().map(|g| (g, WIFI_PORT).into()).collect()
}

/// PC의 인터넷이 이 폰을 거쳐 나가는지. 폰의 데이터 요금이 나올 수 있음.
pub fn carries_internet(phone: SocketAddr) -> bool {
    // 연결만 정하고 보내는 것은 없음.
    let out = local_for((Ipv4Addr::new(1, 1, 1, 1), 53).into());
    out.is_some() && out == local_for(phone)
}

/// 그 주소로 보낼 때 쓰는 이 PC의 주소.
fn local_for(to: SocketAddr) -> Option<IpAddr> {
    let socket = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)).ok()?;
    socket.connect(to).ok()?;
    Some(socket.local_addr().ok()?.ip())
}

#[cfg(not(windows))]
fn gateways() -> Vec<Ipv4Addr> {
    let routes = std::fs::read_to_string("/proc/net/route").unwrap_or_default();
    default_routes(&routes)
        .filter(|(name, _)| {
            let driver = std::fs::read_link(format!("/sys/class/net/{name}/device/driver")).unwrap_or_default();
            driver.file_name().is_some_and(|d| ["rndis_host", "cdc_ncm", "cdc_ether"].iter().any(|k| d == *k))
        })
        .map(|(_, gateway)| gateway)
        .collect()
}

/// (장치, 게이트웨이)
#[cfg(any(not(windows), test))]
fn default_routes(table: &str) -> impl Iterator<Item = (&str, Ipv4Addr)> {
    table.lines().skip(1).filter_map(|line| {
        let mut columns = line.split_whitespace();
        let (name, to, gateway) = (columns.next()?, columns.next()?, columns.next()?);
        let gateway = u32::from_str_radix(gateway, 16).ok()?;
        (to == "00000000" && gateway != 0).then(|| (name, Ipv4Addr::from(gateway.to_ne_bytes())))
    })
}

#[cfg(windows)]
fn gateways() -> Vec<Ipv4Addr> {
    use windows::Win32::Foundation::ERROR_BUFFER_OVERFLOW;
    use windows::Win32::NetworkManagement::IpHelper::*;
    use windows::Win32::NetworkManagement::Ndis::IfOperStatusUp;
    use windows::Win32::Networking::WinSock::{AF_INET, SOCKADDR_IN};

    let flags = GAA_FLAG_INCLUDE_GATEWAYS | GAA_FLAG_SKIP_ANYCAST | GAA_FLAG_SKIP_MULTICAST | GAA_FLAG_SKIP_DNS_SERVER;
    let mut bytes = 16 * 1024u32;
    // 구조체가 8바이트 단위로 놓여야 함.
    let mut buffer: Vec<u64> = Vec::new();
    let mut result = ERROR_BUFFER_OVERFLOW.0;
    for _ in 0..3 {
        buffer.resize(bytes as usize / 8 + 1, 0);
        let first = buffer.as_mut_ptr().cast();
        result = unsafe { GetAdaptersAddresses(AF_INET.0 as u32, flags, None, Some(first), &mut bytes) };
        if result != ERROR_BUFFER_OVERFLOW.0 {
            break;
        }
    }
    let mut found = Vec::new();
    if result != 0 {
        return found;
    }
    let mut next = buffer.as_ptr().cast::<IP_ADAPTER_ADDRESSES_LH>();
    // 성공했으면 목록의 모든 포인터는 buffer 안을 가리키거나 비어 있음.
    while let Some(adapter) = unsafe { next.as_ref() } {
        next = adapter.Next;
        let name = unsafe { adapter.Description.to_string() }.unwrap_or_default();
        if adapter.OperStatus != IfOperStatusUp || !is_tether(&name) {
            continue;
        }
        let mut gateway = adapter.FirstGatewayAddress;
        while let Some(g) = unsafe { gateway.as_ref() } {
            gateway = g.Next;
            let addr = g.Address.lpSockaddr.cast::<SOCKADDR_IN>();
            if let Some(a) = unsafe { addr.as_ref() }.filter(|a| a.sin_family == AF_INET) {
                found.push(Ipv4Addr::from(unsafe { a.sin_addr.S_un.S_addr }.to_ne_bytes()));
            }
        }
    }
    found
}

/// Windows가 폰의 테더링 장치에 붙이는 이름인지.
#[cfg(any(windows, test))]
fn is_tether(description: &str) -> bool {
    let name = description.to_ascii_lowercase();
    name.contains("remote ndis") || name.contains("rndis") || name.contains("usbncm") || name.contains("usb ncm")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn asking_the_system_never_fails() {
        gateways();
        assert!(!carries_internet(([127, 0, 0, 1], WIFI_PORT).into()));
    }

    #[test]
    fn reads_gateways_from_the_route_table() {
        let table = "Iface\tDestination\tGateway \tFlags\n\
                     usb0\t00000000\t812AA8C0\t0003\n\
                     usb0\t002AA8C0\t00000000\t0001\n\
                     wlan0\t00000000\t0100A8C0\t0003\n";
        let found: Vec<_> = default_routes(table).collect();
        #[cfg(target_endian = "little")]
        assert_eq!(found, [("usb0", [192, 168, 42, 129].into()), ("wlan0", [192, 168, 0, 1].into())]);
    }

    #[test]
    fn knows_the_names_windows_uses() {
        assert!(is_tether("Remote NDIS based Internet Sharing Device #2"));
        assert!(is_tether("SAMSUNG Mobile USB Remote NDIS Network Device"));
        assert!(is_tether("UsbNcm Host Device"));
        assert!(!is_tether("Intel(R) Wi-Fi 6 AX201 160MHz"));
        assert!(!is_tether("Realtek PCIe GbE Family Controller"));
    }
}
