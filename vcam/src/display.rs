//! 폰 영상을 카메라로 내보내고, 폰이 없을 때는 안내 화면을 보여 줌.

use std::sync::{Arc, Mutex, Weak};
use std::time::{Duration, Instant};

use crate::notice::{self, Notice};
use crate::shared::{Owner, Shared};
use crate::turn::Turn;

/// 끊겨도 이 시간 안에 돌아오면 마지막 화면이 멈춘 것으로만 보임.
const HOLD: Duration = Duration::from_secs(2);

pub struct Display(Arc<Mutex<Inner>>);

struct Inner {
    /// 카메라를 쓰는 앱이 생기면 열림.
    shared: Option<Shared>,
    /// 폰 영상이 나오는 중이면 `None`. 아니면 보여 줄 안내와 그 시각.
    notice: Option<(Notice, Instant)>,
    shown: bool,
    /// 사용자가 PC에서 송출을 껐는지. 폰 영상이 와도 내보내지 않음.
    off: bool,
    turn: Turn,
    turned: Vec<u8>,
}

impl Display {
    pub fn new(owner: Owner) -> Display {
        let inner = Inner {
            shared: None,
            notice: Some((Notice::Waiting, Instant::now())),
            shown: false,
            off: false,
            turn: Turn::default(),
            turned: Vec::new(),
        };
        let inner = Arc::new(Mutex::new(inner));
        let weak = Arc::downgrade(&inner);
        std::thread::spawn(move || watch(weak, owner));
        Display(inner)
    }

    pub fn frame(&self, width: u32, height: u32, nv12: &[u8]) {
        let mut inner = self.0.lock().unwrap();
        let inner = &mut *inner;
        if inner.off {
            return;
        }
        inner.notice = None;
        inner.shown = false;
        let Some(shared) = &inner.shared else { return };
        if inner.turn.is_none() {
            shared.write(width, height, false, nv12);
        } else {
            inner.turn.apply(nv12, width as usize, height as usize, &mut inner.turned);
            shared.write(width, height, false, &inner.turned);
        }
    }

    pub fn turn(&self, turn: Turn) {
        self.0.lock().unwrap().turn = turn;
    }

    /// 끄면 폰 영상 대신 안내를 보여 줌. 카메라는 그대로 있으므로 쓰던 앱이 오류를 내지 않음.
    pub fn switch(&self, on: bool) {
        let mut inner = self.0.lock().unwrap();
        if inner.off == on {
            inner.off = !on;
            // 켜면 다음 프레임이 바로 덮음.
            let notice = if on { Notice::Waiting } else { Notice::Off };
            inner.notice = Some((notice, Instant::now() + if on { HOLD } else { Duration::ZERO }));
            inner.shown = false;
        }
    }

    /// 폰과 끊겼음을 알림.
    pub fn lost(&self) {
        let mut inner = self.0.lock().unwrap();
        if inner.notice.is_none() && !inner.off {
            inner.notice = Some((Notice::Reconnecting, Instant::now() + HOLD));
        }
    }

    /// 사용자가 폰에서 중지함. 마지막 화면을 남기지 않고 바로 바꿈.
    pub fn stopped(&self) {
        let mut inner = self.0.lock().unwrap();
        if !inner.off {
            inner.notice = Some((Notice::Stopped, Instant::now()));
            inner.shown = false;
        }
    }
}

fn watch(inner: Weak<Mutex<Inner>>, owner: Owner) {
    while let Some(inner) = inner.upgrade() {
        let mut inner = inner.lock().unwrap();
        if inner.shared.is_none() {
            inner.shared = Shared::open(&owner).ok();
        }
        if let (Some(shared), Some((notice, at)), false) = (&inner.shared, inner.notice, inner.shown) {
            if Instant::now() >= at {
                let (width, height, nv12) = notice::draw(notice);
                shared.write(width, height, true, &nv12);
                inner.shown = true;
            }
        }
        drop(inner);
        std::thread::sleep(Duration::from_millis(50));
    }
}
