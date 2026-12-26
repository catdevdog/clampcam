//! 측정. 화면에는 여기서 나온 실측값만 표시.

use std::collections::VecDeque;

/// 폰 시계와 PC 시계의 차이를 왕복 시간이 가장 짧았던 표본으로 추정.
#[derive(Debug, Default)]
pub struct ClockOffset {
    samples: VecDeque<(u64, i64)>,
}

impl ClockOffset {
    const KEEP: usize = 30;

    /// `sent`와 `received`는 PC 시각, `phone`은 폰 시각. 단위는 모두 µs.
    pub fn add(&mut self, sent: u64, received: u64, phone: u64) {
        let rtt = received.saturating_sub(sent);
        let middle = sent + rtt / 2;
        self.samples.push_back((rtt, phone as i64 - middle as i64));
        if self.samples.len() > Self::KEEP {
            self.samples.pop_front();
        }
    }

    pub fn rtt_us(&self) -> Option<u64> {
        self.samples.iter().map(|s| s.0).min()
    }

    /// 폰 시각을 PC 시각으로 바꿈.
    pub fn to_pc(&self, phone_us: u64) -> Option<i64> {
        let best = self.samples.iter().min_by_key(|s| s.0)?;
        Some(phone_us as i64 - best.1)
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Summary {
    pub frames: u64,
    pub fps: f32,
    pub mbps: f32,
    /// 촬영부터 PC 도착까지. 화면 표시까지의 전체 지연이 아님.
    pub latency_p50_ms: Option<f32>,
    pub latency_p95_ms: Option<f32>,
}

/// 최근 구간의 프레임 통계.
#[derive(Debug, Default)]
pub struct VideoStats {
    total: u64,
    window: VecDeque<(u64, usize, Option<i64>)>,
}

impl VideoStats {
    const WINDOW_US: u64 = 2_000_000;

    pub fn add(&mut self, now_us: u64, bytes: usize, latency_us: Option<i64>) {
        self.total += 1;
        self.window.push_back((now_us, bytes, latency_us));
        self.trim(now_us);
    }

    fn trim(&mut self, now_us: u64) {
        while let Some(first) = self.window.front() {
            if now_us.saturating_sub(first.0) <= Self::WINDOW_US {
                break;
            }
            self.window.pop_front();
        }
    }

    pub fn summary(&mut self, now_us: u64) -> Summary {
        self.trim(now_us);
        let (fps, mbps) = match (self.window.front(), self.window.back()) {
            (Some(a), Some(b)) if b.0 > a.0 => {
                let secs = (b.0 - a.0) as f32 / 1e6;
                let bytes: usize = self.window.iter().skip(1).map(|w| w.1).sum();
                ((self.window.len() - 1) as f32 / secs, bytes as f32 * 8.0 / 1e6 / secs)
            }
            _ => (0.0, 0.0),
        };
        let mut lat: Vec<i64> = self.window.iter().filter_map(|w| w.2).collect();
        lat.sort_unstable();
        let pick = |q: f32| {
            let last = lat.len().checked_sub(1)?;
            Some(lat[(last as f32 * q).ceil() as usize] as f32 / 1000.0)
        };
        Summary {
            frames: self.total,
            fps,
            mbps,
            latency_p50_ms: pick(0.5),
            latency_p95_ms: pick(0.95),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn offset_uses_the_fastest_round_trip() {
        let mut c = ClockOffset::default();
        // 실제 차이는 1_000_000. 느린 표본은 한쪽으로 치우친 값.
        c.add(0, 80_000, 1_070_000);
        c.add(100_000, 102_000, 1_101_000);
        assert_eq!(c.rtt_us(), Some(2_000));
        assert_eq!(c.to_pc(1_500_000), Some(500_000));
    }

    #[test]
    fn fps_and_percentiles_cover_only_the_recent_window() {
        let mut s = VideoStats::default();
        s.add(0, 1_000_000, Some(9_000_000));
        for i in 0..61u64 {
            s.add(10_000_000 + i * 33_333, 12_500, Some(20_000 + i as i64 * 1_000));
        }
        let r = s.summary(12_000_000);
        assert_eq!(r.frames, 62);
        assert!((r.fps - 30.0).abs() < 0.1, "{}", r.fps);
        assert!((r.mbps - 3.0).abs() < 0.05, "{}", r.mbps);
        assert_eq!(r.latency_p50_ms, Some(50.0));
        assert_eq!(r.latency_p95_ms, Some(77.0));
    }

    #[test]
    fn a_stalled_stream_reads_zero() {
        let mut s = VideoStats::default();
        s.add(0, 10, None);
        s.add(33_000, 10, None);
        let r = s.summary(60_000_000);
        assert_eq!((r.fps, r.latency_p50_ms), (0.0, None));
    }
}
