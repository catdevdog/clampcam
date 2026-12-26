//! NV12 화면을 좌우로 뒤집거나 180도 돌림.

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Turn {
    pub mirror: bool,
    /// 폰을 거꾸로 걸어 두었을 때 바로 세움.
    pub upside_down: bool,
}

impl Turn {
    pub fn is_none(self) -> bool {
        self == Turn::default()
    }

    /// `out`에 돌린 화면을 채움.
    pub fn apply(self, nv12: &[u8], width: usize, height: usize, out: &mut Vec<u8>) {
        out.resize(nv12.len(), 0);
        let (luma, chroma) = nv12.split_at(width * height);
        let (to_luma, to_chroma) = out.split_at_mut(width * height);
        self.plane::<1>(luma, width, to_luma);
        self.plane::<2>(chroma, width, to_chroma);
    }

    /// 한 화소가 `N`바이트인 면. `row`는 한 줄의 바이트 수.
    fn plane<const N: usize>(self, from: &[u8], row: usize, to: &mut [u8]) {
        let rows = from.len() / row;
        for (y, to) in to.chunks_exact_mut(row).enumerate() {
            let y = if self.upside_down { rows - 1 - y } else { y };
            let from = &from[y * row..][..row];
            // 180도 돌리면 좌우도 바뀜.
            if self.mirror == self.upside_down {
                to.copy_from_slice(from);
            } else {
                let pixels = from.as_chunks::<N>().0.iter().rev();
                to.as_chunks_mut::<N>().0.iter_mut().zip(pixels).for_each(|(to, from)| *to = *from);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 4×2 화면. 색은 화소 네 개마다 두 값씩.
    const FRAME: [u8; 12] = [1, 2, 3, 4, 5, 6, 7, 8, 10, 11, 20, 21];

    fn turned(mirror: bool, upside_down: bool) -> Vec<u8> {
        let mut out = Vec::new();
        Turn { mirror, upside_down }.apply(&FRAME, 4, 2, &mut out);
        out
    }

    #[test]
    fn keeps_colour_pairs_together() {
        assert_eq!(turned(false, false), FRAME);
        assert_eq!(turned(true, false), [4, 3, 2, 1, 8, 7, 6, 5, 20, 21, 10, 11]);
        assert_eq!(turned(false, true), [8, 7, 6, 5, 4, 3, 2, 1, 20, 21, 10, 11]);
        assert_eq!(turned(true, true), [5, 6, 7, 8, 1, 2, 3, 4, 10, 11, 20, 21]);
    }
}
