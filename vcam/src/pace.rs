//! 앱이 고른 프레임 속도에 맞춰 언제 프레임을 줄지 정함.
//!
//! 폰의 속도와 앱의 속도가 달라도 됨. 폰이 더 빠르면 골라서 주고, 늦으면 직전 화면을 한 번 더 줌.

/// 이 시간 동안 새 프레임이 없으면 빈 화면으로 바꿈.
const LOST_AFTER_US: i64 = 2_000_000;

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum Next {
    /// 새 프레임이 오거나 이 시각이 될 때까지 기다림.
    Wait(i64),
    /// 최신 프레임을 줌.
    Frame,
    /// 줄 프레임이 없음.
    Blank,
}

pub struct Pace {
    interval: i64,
    /// 다음 프레임을 줄 시각.
    due: i64,
    /// 마지막으로 준 프레임 번호와, 그 프레임을 처음 본 시각.
    seen: (u32, i64),
    waited: bool,
}

impl Pace {
    pub fn new(fps: u32, now: i64) -> Pace {
        Pace { interval: 1_000_000 / i64::from(fps.max(1)), due: now, seen: (0, now), waited: false }
    }

    /// 앱이 프레임을 요청한 동안 반복해서 부름. `latest`는 최신 프레임 번호, `still`은 그 화면을 계속 보여 줄지 여부.
    pub fn next(&mut self, now: i64, latest: u32, still: bool) -> Next {
        let open = self.due - self.interval / 4;
        if now < open {
            // 이 시간 안에 온 프레임은 기다려서 받은 것이 아님.
            self.waited = false;
            return Next::Wait(open);
        }
        if latest != self.seen.0 {
            // 기다리다 받았으면 폰의 박자에 맞춤.
            self.due = if self.waited { now } else { self.due.max(now - self.interval) } + self.interval;
            self.seen = (latest, now);
            self.waited = false;
            return Next::Frame;
        }
        let close = self.due + self.interval / 2;
        if now < close {
            self.waited = true;
            return Next::Wait(close);
        }
        self.due = now + self.interval;
        self.waited = false;
        if latest == 0 || (!still && now - self.seen.1 > LOST_AFTER_US) {
            Next::Blank
        } else {
            Next::Frame
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 폰이 `camera_fps`로 `seconds`초 동안 보낼 때, 앱이 `app_fps`로 받은 (시각, 프레임 번호).
    fn run(camera_fps: i64, app_fps: u32, seconds: i64, jitter: i64) -> Vec<(i64, u32)> {
        let arrival = |n: i64| n * 1_000_000 / camera_fps + 5_000 + (n * 7919 % 100) * jitter / 100;
        let latest = |t: i64| (0..).take_while(|&n| arrival(n) <= t).count() as u32;
        let (mut t, mut out) = (0, vec![]);
        let mut pace = Pace::new(app_fps, 0);
        while t < seconds * 1_000_000 {
            match pace.next(t, latest(t), false) {
                Next::Wait(until) => {
                    let next = arrival(latest(t) as i64);
                    t = if next > t { until.min(next) } else { until };
                }
                Next::Frame => out.push((t, latest(t))),
                Next::Blank => {}
            }
        }
        out
    }

    fn unique(frames: &[(i64, u32)]) -> usize {
        let mut n: Vec<_> = frames.iter().map(|f| f.1).collect();
        n.dedup();
        n.len()
    }

    #[test]
    fn same_speed_passes_every_frame_as_it_arrives() {
        for jitter in [0, 6_000] {
            let f = run(30, 30, 10, jitter);
            assert!((298..=302).contains(&f.len()), "{}", f.len());
            assert!(unique(&f) >= 296, "{}", unique(&f));
        }
    }

    #[test]
    fn a_faster_phone_is_thinned_out_evenly() {
        let f = run(60, 30, 10, 0);
        assert!((298..=302).contains(&f.len()), "{}", f.len());
        assert_eq!(unique(&f), f.len());
        assert!(f.windows(2).skip(2).all(|w| (20_000..46_000).contains(&(w[1].0 - w[0].0))));
    }

    #[test]
    fn a_slower_phone_is_filled_with_repeats() {
        let f = run(15, 30, 10, 0);
        assert!(f.len() >= 220, "{}", f.len());
        assert!(unique(&f) >= 148);
    }

    #[test]
    fn a_lost_phone_becomes_blank_but_a_still_stays() {
        let mut p = Pace::new(30, 0);
        assert_eq!(p.next(0, 1, false), Next::Frame);
        let answer = |p: &mut Pace, mut t: i64, still| loop {
            match p.next(t, 1, still) {
                Next::Wait(until) => t = until,
                other => return other,
            }
        };
        assert_eq!(answer(&mut p, 1_500_000, false), Next::Frame);
        assert_eq!(answer(&mut p, 2_500_000, false), Next::Blank);
        assert_eq!(answer(&mut p, 9_000_000, true), Next::Frame);
    }

    #[test]
    fn no_frame_yet_is_blank() {
        let mut p = Pace::new(30, 0);
        assert!(matches!(p.next(0, 0, false), Next::Wait(_)));
        assert_eq!(p.next(20_000, 0, false), Next::Blank);
    }
}
