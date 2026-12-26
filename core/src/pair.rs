//! QR 코드로 폰을 등록.
//!
//! QR 코드에는 이 PC의 지문과 한 번만 쓰는 값이 들어 있음. 폰은 지문으로 PC를 확인하고,
//! PC는 폰이 보낸 증거로 QR 코드를 본 폰인지 확인함.

use ring::digest::{digest, SHA256};
use ring::hmac;
use ring::rand::{SecureRandom, SystemRandom};

use crate::identity::{from_hex, to_hex, Id};

const PREFIX: &str = "clampcam:1:";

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
    fn base64_without_padding() {
        assert_eq!(["", "f", "fo", "foo", "foob"].map(|s| base64url(s.as_bytes())), ["", "Zg", "Zm8", "Zm9v", "Zm9vYg"]);
        assert_eq!(base64url(&[0xfb, 0xff]), "-_8");
    }
}
