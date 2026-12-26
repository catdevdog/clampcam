//! NV12 프레임을 앱이 고른 크기에 맞춤. 비율이 다르면 남는 곳을 어둡게 채움.

/// 빈 화면의 밝기. 앱 화면의 #161616과 같음.
pub const DARK: u8 = 35;

/// 쓸 곳. `pitch`는 한 줄의 바이트 수.
pub struct Target<'a> {
    pub data: &'a mut [u8],
    pub pitch: usize,
    pub width: usize,
    pub height: usize,
}

impl Target<'_> {
    /// 필요한 최소 길이.
    pub fn len_needed(pitch: usize, height: usize) -> usize {
        pitch * height * 3 / 2
    }

    pub fn clear(&mut self) {
        let (luma, chroma) = self.data.split_at_mut(self.pitch * self.height);
        luma.fill(DARK);
        chroma.fill(128);
    }

    /// 여백 없는 `width`×`height` NV12를 그림.
    pub fn draw(&mut self, nv12: &[u8], width: usize, height: usize) {
        let (w, h) = fit(width, height, self.width, self.height);
        if (w, h) != (self.width, self.height) {
            self.clear();
        }
        let (left, top) = ((self.width - w) / 4 * 2, (self.height - h) / 4 * 2);
        let (luma, chroma) = self.data.split_at_mut(self.pitch * self.height);
        let (src_luma, src_chroma) = nv12.split_at(width * height);
        plane::<1>(src_luma, (width, height), &mut luma[top * self.pitch + left..], self.pitch, (w, h));
        plane::<2>(
            src_chroma,
            (width / 2, height / 2),
            &mut chroma[top / 2 * self.pitch + left..],
            self.pitch,
            (w / 2, h / 2),
        );
    }
}

/// 비율을 지키며 들어가는 가장 큰 크기. 짝수로 맞춤.
fn fit(width: usize, height: usize, max_width: usize, max_height: usize) -> (usize, usize) {
    if width * max_height >= height * max_width {
        (max_width, (height * max_width / width / 2 * 2).max(2))
    } else {
        ((width * max_height / height / 2 * 2).max(2), max_height)
    }
}

/// 한 화소가 `N`바이트인 면을 선형 보간으로 늘이거나 줄임.
fn plane<const N: usize>(src: &[u8], (sw, sh): (usize, usize), dst: &mut [u8], pitch: usize, (w, h): (usize, usize)) {
    if (sw, sh) == (w, h) {
        for (from, to) in src.chunks_exact(sw * N).zip(dst.chunks_mut(pitch)) {
            to[..sw * N].copy_from_slice(from);
        }
        return;
    }
    let columns: Vec<_> = (0..w).map(|x| position(x, w, sw)).collect();
    for y in 0..h {
        let (y0, y1, fy) = position(y, h, sh);
        let (upper, lower) = (&src[y0 * sw * N..][..sw * N], &src[y1 * sw * N..][..sw * N]);
        let out = &mut dst[y * pitch..][..w * N];
        for (out, &(x0, x1, fx)) in out.as_chunks_mut::<N>().0.iter_mut().zip(&columns) {
            for c in 0..N {
                let mix = |row: &[u8]| row[x0 * N + c] as u32 * (256 - fx) + row[x1 * N + c] as u32 * fx;
                out[c] = ((mix(upper) * (256 - fy) + mix(lower) * fy + (1 << 15)) >> 16) as u8;
            }
        }
    }
}

/// 출력 화소의 가운데가 놓이는 원본 화소 둘과, 두 번째 화소의 비중(0..256).
fn position(i: usize, out: usize, src: usize) -> (usize, usize, u32) {
    let at = ((2 * i + 1) * src * 128 / out).saturating_sub(128);
    let first = (at / 256).min(src - 1);
    (first, (first + 1).min(src - 1), (at % 256) as u32)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn image(w: usize, h: usize, f: impl Fn(usize, usize) -> u8) -> Vec<u8> {
        let mut v: Vec<u8> = (0..h).flat_map(|y| (0..w).map(move |x| (x, y))).map(|(x, y)| f(x, y)).collect();
        v.extend((0..w * h / 2).map(|i| if i % 2 == 0 { 90 } else { 200 }));
        v
    }

    fn draw(nv12: &[u8], (w, h): (usize, usize), (tw, th): (usize, usize), pitch: usize) -> Vec<u8> {
        let mut data = vec![7; Target::len_needed(pitch, th)];
        Target { data: &mut data, pitch, width: tw, height: th }.draw(nv12, w, h);
        data
    }

    #[test]
    fn same_size_is_copied_and_padding_is_left_alone() {
        let src = image(8, 4, |x, y| (x + y * 8) as u8);
        let out = draw(&src, (8, 4), (8, 4), 10);
        for y in 0..6 {
            assert_eq!(out[y * 10..][..8], src[y * 8..][..8]);
            assert_eq!(out[y * 10 + 8..][..2], [7, 7]);
        }
    }

    #[test]
    fn scaling_keeps_a_gradient_and_colour() {
        let src = image(1920, 1080, |x, _| (x / 8) as u8);
        let out = draw(&src, (1920, 1080), (1280, 720), 1280);
        for y in [0, 359, 719] {
            for x in 0..1280 {
                let expected = (x as f32 * 1.5 + 0.25) / 8.0;
                assert!((out[y * 1280 + x] as f32 - expected).abs() <= 1.0, "{x},{y}");
            }
        }
        assert!(out[1280 * 720..].chunks(2).all(|c| c == [90, 200]));
    }

    #[test]
    fn other_shapes_are_centred_on_a_dark_background() {
        let src = image(640, 480, |_, _| 255);
        let out = draw(&src, (640, 480), (1280, 720), 1280);
        let row = &out[360 * 1280..][..1280];
        assert_eq!(row.iter().filter(|&&v| v == 255).count(), 960);
        assert_eq!((row[0], row[159], row[160], row[1119], row[1120]), (DARK, DARK, 255, 255, DARK));
        let chroma = &out[1280 * 720 + 180 * 1280..][..1280];
        assert_eq!((chroma[0], chroma[160], chroma[161]), (128, 90, 200));
    }

    #[test]
    fn odd_shapes_do_not_go_out_of_bounds() {
        for (w, h) in [(2, 1080), (1920, 2), (2, 2), (1080, 1080), (608, 1080)] {
            for target in [(1920, 1080), (1280, 720)] {
                draw(&image(w, h, |_, _| 1), (w, h), target, target.0);
            }
        }
    }
}
