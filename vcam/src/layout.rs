//! 공유 메모리에 NV12 프레임을 주고받는 방법.
//!
//! 칸 3개를 돌아가며 씀. 읽는 쪽은 잠금 없이 최신 칸을 읽고, 읽는 동안 덮어써졌으면 다시 읽음.

use std::sync::atomic::{fence, AtomicU32, Ordering::*};

pub const MAX_WIDTH: u32 = 1920;
pub const MAX_HEIGHT: u32 = 1080;

const SLOTS: u32 = 3;
const SLOT_LEN: usize = nv12_len(MAX_WIDTH, MAX_HEIGHT);
const DATA: usize = 4096;
const VERSION: u32 = 1;

/// 공유 메모리 전체 크기.
pub const SIZE: usize = DATA + SLOTS as usize * SLOT_LEN;

pub const fn nv12_len(width: u32, height: u32) -> usize {
    width as usize * height as usize * 3 / 2
}

#[repr(C)]
struct Header {
    version: AtomicU32,
    /// 마지막으로 완성된 프레임 번호. 0이면 아직 없음. 칸 번호는 `번호 % SLOTS`.
    latest: AtomicU32,
    slots: [Slot; SLOTS as usize],
}

#[repr(C)]
struct Slot {
    /// 이 칸에 든 프레임 번호. 쓰는 중이면 0.
    number: AtomicU32,
    width: AtomicU32,
    height: AtomicU32,
    /// 다음 프레임이 오지 않아도 계속 보여 줄 화면인지.
    still: AtomicU32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Info {
    pub number: u32,
    pub width: u32,
    pub height: u32,
    pub still: bool,
}

/// 공유 메모리를 가리킴. 쓰는 쪽은 하나여야 함.
#[derive(Clone, Copy)]
pub struct Frames(*mut u8);

unsafe impl Send for Frames {}

impl Frames {
    /// # Safety
    ///
    /// `base`는 [`SIZE`]바이트 이상이고 4바이트로 정렬된 메모리여야 하며, 사용하는 동안 유효해야 함.
    pub unsafe fn new(base: *mut u8) -> Frames {
        Frames(base)
    }

    fn header(&self) -> &Header {
        unsafe { &*self.0.cast() }
    }

    fn slot(&self, number: u32) -> (&Slot, *mut u8) {
        let i = (number % SLOTS) as usize;
        (&self.header().slots[i], unsafe { self.0.add(DATA + i * SLOT_LEN) })
    }

    /// 여백 없는 NV12 한 장을 씀.
    pub fn write(&self, width: u32, height: u32, still: bool, nv12: &[u8]) {
        assert!(valid(width, height) && nv12.len() == nv12_len(width, height));
        let header = self.header();
        header.version.store(VERSION, Relaxed);
        let number = header.latest.load(Relaxed).checked_add(1).unwrap_or(1);
        let (slot, data) = self.slot(number);
        slot.number.store(0, Relaxed);
        fence(Release);
        slot.width.store(width, Relaxed);
        slot.height.store(height, Relaxed);
        slot.still.store(still.into(), Relaxed);
        unsafe { data.copy_from_nonoverlapping(nv12.as_ptr(), nv12.len()) };
        slot.number.store(number, Release);
        header.latest.store(number, Release);
    }

    /// 마지막 프레임 번호.
    pub fn latest(&self) -> u32 {
        self.header().latest.load(Acquire)
    }

    /// 마지막 프레임 번호와, 그 화면을 계속 보여 줄지 여부.
    pub fn peek(&self) -> (u32, bool) {
        let number = self.latest();
        (number, self.slot(number).0.still.load(Relaxed) != 0)
    }

    /// 최신 프레임을 `copy`로 넘김. 읽는 동안 덮어써지면 `copy`를 다시 부름.
    ///
    /// 쓰는 쪽은 권한이 낮은 프로그램이므로 크기를 그대로 믿지 않음.
    pub fn read(&self, mut copy: impl FnMut(Info, &[u8])) -> Option<Info> {
        if self.header().version.load(Relaxed) != VERSION {
            return None;
        }
        for _ in 0..4 {
            let number = self.latest();
            let (slot, data) = self.slot(number);
            if number == 0 || slot.number.load(Acquire) != number {
                continue;
            }
            let info = Info {
                number,
                width: slot.width.load(Relaxed),
                height: slot.height.load(Relaxed),
                still: slot.still.load(Relaxed) != 0,
            };
            if !valid(info.width, info.height) {
                continue;
            }
            copy(info, unsafe { std::slice::from_raw_parts(data, nv12_len(info.width, info.height)) });
            fence(Acquire);
            if slot.number.load(Relaxed) == number {
                return Some(info);
            }
        }
        None
    }
}

/// 이 크기의 프레임을 넘길 수 있는지.
pub fn valid(width: u32, height: u32) -> bool {
    let ok = |v: u32, max: u32| v > 0 && v <= max && v.is_multiple_of(2);
    ok(width, MAX_WIDTH) && ok(height, MAX_HEIGHT)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicBool;

    fn memory() -> (Vec<u64>, Frames) {
        let mut m = vec![0u64; SIZE / 8 + 1];
        let f = unsafe { Frames::new(m.as_mut_ptr().cast()) };
        (m, f)
    }

    #[test]
    fn returns_the_newest_frame() {
        let (_m, f) = memory();
        assert_eq!(f.read(|_, _| panic!()), None);
        for v in 1..=7u8 {
            f.write(4, 2, v == 7, &[v; 12]);
        }
        let mut got = vec![];
        let info = f.read(|_, d| got = d.to_vec()).unwrap();
        assert_eq!(info, Info { number: 7, width: 4, height: 2, still: true });
        assert_eq!(got, [7; 12]);
    }

    #[test]
    fn rejects_sizes_that_do_not_fit() {
        let (_m, f) = memory();
        f.write(4, 2, false, &[1; 12]);
        for (w, h) in [(0, 2), (4, 0), (1922, 2), (4, 1082), (3, 2), (u32::MAX, u32::MAX)] {
            f.slot(1).0.width.store(w, Relaxed);
            f.slot(1).0.height.store(h, Relaxed);
            assert_eq!(f.read(|_, _| panic!("{w}x{h}")), None);
        }
    }

    #[test]
    fn number_wraps_without_using_zero() {
        let (_m, f) = memory();
        f.header().latest.store(u32::MAX, Relaxed);
        f.write(2, 2, false, &[1; 6]);
        assert_eq!(f.read(|_, _| {}).unwrap().number, 1);
    }

    /// 한 프레임 안에서는 값이 모두 같아야 함. 섞이면 화면이 찢어진 것.
    #[test]
    fn readers_never_accept_a_torn_frame() {
        let (_m, f) = memory();
        let done = AtomicBool::new(false);
        let len = nv12_len(640, 360);
        f.write(640, 360, false, &vec![0; len]);
        std::thread::scope(|s| {
            let (writer, done) = (f, &done);
            s.spawn(move || {
                let writer = writer;
                for i in 0..4000u32 {
                    writer.write(640, 360, false, &vec![i as u8; len]);
                }
                done.store(true, Relaxed);
            });
            while !done.load(Relaxed) {
                let mut same = true;
                let info = f.read(|_, d| {
                    let copy = d.to_vec();
                    same = copy.iter().all(|&b| b == copy[0]);
                });
                assert!(info.is_none() || same);
            }
        });
    }
}
