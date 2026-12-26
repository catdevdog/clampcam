//! 받은 영상을 화면에 그대로 보냄. 화면이 따라오지 못하면 쌓지 않고 다음 키프레임부터 다시 보냄.

use std::sync::Mutex;

use clampcam_core::receive::Data;

/// 화면이 아직 처리하지 않은 프레임이 이보다 많으면 멈춤.
const LIMIT: u32 = 45;

type Send = Box<dyn Fn(Vec<u8>) + std::marker::Send>;

#[derive(Default)]
pub struct Preview(Mutex<Inner>);

#[derive(Default)]
struct Inner {
    send: Option<Send>,
    config: Vec<u8>,
    /// 키프레임을 보낸 뒤부터 이어서 보낼 수 있음.
    flowing: bool,
    ahead: u32,
}

impl Preview {
    /// 이 뒤에 키프레임을 요청해야 영상이 나옴.
    pub fn open(&self, send: Send) {
        let mut inner = self.0.lock().unwrap();
        if !inner.config.is_empty() {
            send(packet(Data::Config, &inner.config));
        }
        *inner = Inner { send: Some(send), config: std::mem::take(&mut inner.config), ..Inner::default() };
    }

    pub fn close(&self) {
        self.0.lock().unwrap().send = None;
    }

    /// 새 연결의 첫 영상이 오기 전에 부름.
    pub fn reset(&self) {
        let mut inner = self.0.lock().unwrap();
        inner.config.clear();
        inner.flowing = false;
    }

    pub fn data(&self, kind: Data, bytes: &[u8]) {
        let mut inner = self.0.lock().unwrap();
        if kind == Data::Config {
            inner.config = bytes.to_vec();
        }
        let Some(send) = &inner.send else { return };
        match kind {
            Data::Config => return send(packet(kind, bytes)),
            Data::Keyframe if inner.ahead < LIMIT => {}
            Data::Frame if inner.ahead < LIMIT && inner.flowing => {}
            _ => return inner.flowing = false,
        }
        send(packet(kind, bytes));
        inner.flowing = true;
        inner.ahead += 1;
    }

    /// 화면이 `count`개를 처리함. 멈춰 있어서 키프레임이 필요하면 `true`.
    pub fn seen(&self, count: u32) -> bool {
        let mut inner = self.0.lock().unwrap();
        inner.ahead = inner.ahead.saturating_sub(count);
        !inner.flowing && inner.ahead < LIMIT / 2
    }
}

/// 첫 바이트가 종류.
fn packet(kind: Data, bytes: &[u8]) -> Vec<u8> {
    let kind = match kind {
        Data::Config => 0,
        Data::Keyframe => 1,
        Data::Frame => 2,
    };
    let mut packet = Vec::with_capacity(bytes.len() + 1);
    packet.push(kind);
    packet.extend_from_slice(bytes);
    packet
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc::channel;

    #[test]
    fn stops_when_the_screen_falls_behind_and_resumes_at_a_keyframe() {
        let preview = Preview::default();
        preview.data(Data::Config, &[9]);
        let (tx, rx) = channel();
        preview.open(Box::new(move |p| tx.send(p[0]).unwrap()));
        preview.data(Data::Frame, &[0]);
        assert_eq!(rx.try_iter().collect::<Vec<_>>(), [0], "키프레임 전에는 설정만");

        preview.data(Data::Keyframe, &[0]);
        (0..100).for_each(|_| preview.data(Data::Frame, &[0]));
        assert_eq!(rx.try_iter().count() as u32, LIMIT);
        assert!(!preview.seen(5));
        assert!(preview.seen(LIMIT - 5));
        preview.data(Data::Frame, &[0]);
        assert_eq!(rx.try_iter().count(), 0);
        preview.data(Data::Keyframe, &[0]);
        preview.data(Data::Frame, &[0]);
        assert_eq!(rx.try_iter().collect::<Vec<_>>(), [1, 2]);
    }
}
