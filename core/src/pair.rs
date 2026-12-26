//! QR 코드로 폰을 등록.
//!
//! QR 코드에는 이 PC의 지문과 한 번만 쓰는 값이 들어 있음. 폰은 지문으로 PC를 확인하고,
//! PC는 폰이 보낸 증거로 QR 코드를 본 폰인지 확인함.

use std::io;
use std::net::SocketAddr;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use ring::digest::{digest, SHA256};
use ring::hmac;
use ring::rand::{SecureRandom, SystemRandom};

use crate::find::Finder;
use crate::identity::{from_hex, to_hex, Id, Phone};
use crate::session::{self, ConnectError, Pc};
use crate::tether;
use crate::WIFI_PORT;

const PREFIX: &str = "clampcam:1:";
const TETHER_INTERVAL: Duration = Duration::from_secs(1);

pub struct PairingCode {
    pc: Id,
    token: [u8; 16],
}

impl PairingCode {
    pub fn new(pc: Id) -> PairingCode {
        let mut token = [0; 16];
        SystemRandom::new().fill(&mut token).expect("난수를 만들 수 없음");
        PairingCode { pc, token }
    }

    /// QR 코드에 담을 글자.
    pub fn text(&self) -> String {
        format!("{PREFIX}{}", base64url(&[&self.pc.0[..], &self.token].concat()))
    }

    /// QR 코드를 읽은 폰이 네트워크에 알리는 값.
    pub fn hint(&self) -> String {
        to_hex(&digest(&SHA256, &[b"clampcam-find", &self.token[..]].concat()).as_ref()[..8])
    }

    /// `phone`은 연결에서 직접 확인한 지문이어야 함.
    pub fn verify(&self, phone: Id, proof: &str) -> bool {
        let key = hmac::Key::new(hmac::HMAC_SHA256, &self.token);
        let message = [b"clampcam-pair", &self.pc.0[..], &phone.0].concat();
        from_hex(proof).is_some_and(|p| hmac::verify(&key, &message, &p).is_ok())
    }
}

/// QR 코드를 보여 주는 동안 그 코드를 읽은 폰을 찾아 등록함.
pub struct Pairing {
    pc: Arc<Pc>,
    code: PairingCode,
    finder: Finder,
    /// 테더링 주소를 마지막으로 돌려준 때.
    tethered: Mutex<Option<Instant>>,
}

impl Pairing {
    pub fn start(pc: Arc<Pc>) -> io::Result<Pairing> {
        Ok(Pairing { code: PairingCode::new(pc.identity.id), finder: Finder::start()?, pc, tethered: Mutex::default() })
    }

    /// QR 코드에 담을 글자.
    pub fn text(&self) -> String {
        self.code.text()
    }

    /// 코드를 읽었다고 알린 폰의 주소. 테더링한 폰은 알림이 오지 않을 수 있어 항상 넣음.
    pub fn found(&self) -> Vec<SocketAddr> {
        let hint = self.code.hint();
        let found = self.finder.phones().into_iter().filter(|f| f.pair.as_deref() == Some(&hint)).flat_map(|f| f.addrs);
        let mut found: Vec<_> = found.collect();
        // 코드를 읽었는지는 접속해야 알 수 있으므로 너무 자주 하지 않음.
        let mut last = self.tethered.lock().unwrap();
        if last.is_none_or(|at| at.elapsed() >= TETHER_INTERVAL) {
            *last = Some(Instant::now());
            found.extend(tether::phones());
        }
        found
    }

    /// 코드를 읽은 폰이면 등록할 정보를 돌려줌. 아직 읽지 않았으면 `None`.
    pub fn try_at(&self, addr: SocketAddr) -> Result<Option<Phone>, ConnectError> {
        let mut phone = session::pair(&self.pc, addr, &self.code, Duration::from_secs(2))?;
        // 테더링 주소는 다음에 Wi-Fi로 찾을 때 쓸모가 없음.
        if let Some(phone) = phone.as_mut().filter(|_| tether::phones().contains(&addr)) {
            phone.addr = None;
        }
        Ok(phone)
    }
}

/// 폰에 나온 주소를 읽음. 포트가 없으면 기본 포트.
pub fn parse_addr(text: &str) -> Option<SocketAddr> {
    let text = text.trim();
    text.parse().ok().or_else(|| Some(SocketAddr::new(text.parse().ok()?, WIFI_PORT)))
}

fn base64url(bytes: &[u8]) -> String {
    const LETTERS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let mut out = String::new();
    for chunk in bytes.chunks(3) {
        let n = chunk.iter().fold(0u32, |n, b| n << 8 | *b as u32) << (8 * (3 - chunk.len()));
        for i in 0..=chunk.len() {
            out.push(LETTERS[(n >> (18 - 6 * i) & 63) as usize] as char);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_the_phone() {
        let all: serde_json::Value = serde_json::from_str(include_str!("../../protocol/vectors.json")).unwrap();
        let text = |key: &str| all["pairing"][key].as_str().unwrap();
        let id = |key| Id(from_hex(text(key)).unwrap().try_into().unwrap());
        let code = PairingCode { pc: id("pc_id"), token: from_hex(text("token")).unwrap().try_into().unwrap() };
        assert_eq!(code.text(), text("qr"));
        assert_eq!(code.hint(), text("hint"));
        assert!(code.verify(id("phone_id"), text("proof")));
        // 다른 폰이 가로챈 증거는 쓸 수 없음.
        assert!(!code.verify(id("pc_id"), text("proof")));
        assert!(!code.verify(id("phone_id"), ""));
        assert!(!PairingCode::new(id("pc_id")).verify(id("phone_id"), text("proof")));
    }

    #[test]
    fn reads_the_address_shown_on_the_phone() {
        assert_eq!(parse_addr(" 192.168.0.5\r\n"), Some(([192, 168, 0, 5], WIFI_PORT).into()));
        assert_eq!(parse_addr("192.168.0.5:40000"), Some(([192, 168, 0, 5], 40000).into()));
        assert_eq!(parse_addr("192.168.0"), None);
    }

    #[test]
    fn base64_without_padding() {
        assert_eq!(["", "f", "fo", "foo", "foob"].map(|s| base64url(s.as_bytes())), ["", "Zg", "Zm8", "Zm9v", "Zm9vYg"]);
        assert_eq!(base64url(&[0xfb, 0xff]), "-_8");
    }
}
