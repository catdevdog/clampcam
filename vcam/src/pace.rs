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
    /// 마지막으로 프레임을 준 시각.
    sent: i64,
    /// 마지막으로 준 프레임 번호와, 그 프레임을 처음 본 시각.
    seen: (u32, i64),
    /// 폰이 프레임을 보내는 평균 간격.
    phone: i64,
    waited: bool,
}

impl Pace {
    pub fn new(fps: u32, now: i64) -> Pace {
        let interval = 1_000_000 / i64::from(fps.max(1));
        Pace { interval, due: now, sent: now - interval, seen: (0, now), phone: interval, waited: false }
    }

    /// 앱이 프레임을 요청한 동안 반복해서 부름. `latest`는 최신 프레임 번호, `still`은 그 화면을 계속 보여 줄지 여부.
    pub fn next(&mut self, now: i64, latest: u32, still: bool) -> Next {
        // 폰이 더 빠르면 정한 시각에 골라서 주고, 아니면 도착하는 대로 줌.
        let thin_out = self.phone * 4 < self.interval * 3;
        let open = if thin_out { self.due - self.interval / 4 } else { self.sent + self.interval / 2 };
        if now < open {
            // 이 시간 안에 온 프레임은 기다려서 받은 것이 아님.
            self.waited = false;
            return Next::Wait(open);
        }
        if latest != self.seen.0 {
            let gap = (now - self.seen.1) / i64::from(latest.wrapping_sub(self.seen.0).clamp(1, 1000));
            if gap < 500_000 {
                self.phone += (gap - self.phone) / 8;
            }
            // 기다리다 받았으면 폰의 박자에 맞춤.
            self.due = if thin_out && !self.waited { self.due.max(now - self.interval) } else { now } + self.interval;
            self.seen = (latest, now);
            self.sent = now;
            self.waited = false;
            return Next::Frame;
        }
        // 곧 올 것 같을 때만 조금 더 기다림. 아니면 직전 화면을 제때 한 번 더 줌.
        let expected = self.seen.1 + self.phone;
        let soon = expected < self.due + self.interval / 2 && self.due < expected + self.phone;
        let close = self.due + if soon { self.interval / 2 } else { 0 };
        if now < close {
            self.waited = true;
            return Next::Wait(close);
        }
        self.due = now + self.interval;
        self.sent = now;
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
        // 폰의 속도를 알아내는 처음 0.5초는 뺌.
        let f: Vec<_> = run(60, 30, 10, 0).into_iter().filter(|f| f.0 > 500_000).collect();
        assert!((284..=286).contains(&f.len()), "{}", f.len());
        assert_eq!(unique(&f), f.len());
        assert!(f.windows(2).all(|w| (30_000..37_000).contains(&(w[1].0 - w[0].0))));
    }

    #[test]
    fn a_slower_phone_is_filled_with_repeats() {
        for (phone, app) in [(15, 30), (30, 60)] {
            for jitter in [0, 4_000] {
                let f = run(phone, app, 10, jitter);
                let expected = app as usize * 10;
                assert!(f.len().abs_diff(expected) <= expected / 25, "{phone}→{app}: {}", f.len());
                assert!(unique(&f) >= phone as usize * 10 - 3);
            }
        }
    }

    /// 폰이 보낸 뒤 앱이 받기까지 기다리게 하는 시간.
    #[test]
    fn frames_are_not_held_back() {
        for (phone, app) in [(30, 30), (30, 60), (15, 30), (24, 30)] {
            let f = run(phone, app, 10, 0);
            let arrival = |n: u32| i64::from(n - 1) * 1_000_000 / phone + 5_000;
            let mut fresh = f.clone();
            fresh.dedup_by_key(|f| f.1);
            let late = fresh.iter().skip(30).map(|&(t, n)| t - arrival(n)).max().unwrap();
            assert!(late < 2_000, "{phone}→{app}: {late}us");
        }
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
        assert!(!matches!(p.next(0, 0, false), Next::Frame));
        assert_eq!(p.next(60_000, 0, false), Next::Blank);
    }
}
