//! 폰 영상이 없을 때 카메라에 나오는 화면.

use crate::layout::nv12_len;
use crate::scale::DARK;

const WIDTH: usize = 1280;
const HEIGHT: usize = 720;
/// 글자 밝기. #A6A6A6.
const TEXT: u32 = 158;

#[derive(Clone, Copy, Debug)]
pub enum Notice {
    Waiting,
    Reconnecting,
    Stopped,
    Off,
}

/// Windows의 표시 언어가 한국어인지. 아니면 영어로 보여 줌.
#[cfg(windows)]
fn korean() -> bool {
    use windows::Win32::Globalization::GetUserDefaultUILanguage;
    // 아래 10비트가 언어, 위쪽은 지역.
    unsafe { GetUserDefaultUILanguage() & 0x3ff == 0x12 }
}

#[cfg(not(windows))]
fn korean() -> bool {
    true
}

/// `(가로, 세로, NV12)`.
pub fn draw(notice: Notice) -> (u32, u32, Vec<u8>) {
    draw_in(notice, korean())
}

fn draw_in(notice: Notice, korean: bool) -> (u32, u32, Vec<u8>) {
    let (ko, en): (&[u8], &[u8]) = match notice {
        Notice::Waiting => (include_bytes!("../assets/waiting-ko.pgm"), include_bytes!("../assets/waiting-en.pgm")),
        Notice::Reconnecting => {
            (include_bytes!("../assets/reconnecting-ko.pgm"), include_bytes!("../assets/reconnecting-en.pgm"))
        }
        Notice::Stopped => (include_bytes!("../assets/stopped-ko.pgm"), include_bytes!("../assets/stopped-en.pgm")),
        Notice::Off => (include_bytes!("../assets/off-ko.pgm"), include_bytes!("../assets/off-en.pgm")),
    };
    let (w, h, text) = parse(if korean { ko } else { en });
    let mut out = vec![128; nv12_len(WIDTH as u32, HEIGHT as u32)];
    out[..WIDTH * HEIGHT].fill(DARK);
    let (left, top) = ((WIDTH - w) / 2, (HEIGHT - h) / 2);
    for (y, row) in text.chunks_exact(w).enumerate() {
        let to = &mut out[(top + y) * WIDTH + left..][..w];
        for (to, &a) in to.iter_mut().zip(row) {
            *to = ((TEXT * u32::from(a) + u32::from(DARK) * (255 - u32::from(a))) / 255) as u8;
        }
    }
    (WIDTH as u32, HEIGHT as u32, out)
}

/// 이진 PGM. 화소마다 글자가 덮은 정도(0..255).
fn parse(pgm: &[u8]) -> (usize, usize, &[u8]) {
    let mut lines = pgm.splitn(4, |&b| b == b'\n');
    assert_eq!(lines.next(), Some(&b"P5"[..]));
    let size = std::str::from_utf8(lines.next().unwrap()).unwrap();
    let (w, h) = size.split_once(' ').unwrap();
    lines.next();
    (w.parse().unwrap(), h.parse().unwrap(), lines.next().unwrap())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_is_in_the_middle() {
        let all = [Notice::Waiting, Notice::Reconnecting, Notice::Stopped, Notice::Off];
        for (notice, korean) in all.into_iter().flat_map(|n| [(n, true), (n, false)]) {
            let (w, h, nv12) = draw_in(notice, korean);
            assert_eq!(nv12.len(), nv12_len(w, h));
            let lit: Vec<_> = (0..WIDTH * HEIGHT).filter(|&i| nv12[i] > 100).map(|i| (i % WIDTH, i / WIDTH)).collect();
            let middle = |v: Vec<usize>| (v.iter().min().unwrap() + v.iter().max().unwrap()) / 2;
            assert!(lit.len() > 500);
            assert!(middle(lit.iter().map(|p| p.0).collect()).abs_diff(WIDTH / 2) < 8);
            assert!(middle(lit.iter().map(|p| p.1).collect()).abs_diff(HEIGHT / 2) < 8);
        }
    }
}
