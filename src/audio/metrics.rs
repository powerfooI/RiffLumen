//! Bounded monitoring telemetry. The callback publishes one timing sample.
//! Only the diagnostics reader copies and selects percentiles.
use std::sync::atomic::{AtomicU32, AtomicUsize, Ordering::Relaxed};
use std::time::Duration;

const WINDOW: usize = 256;

pub(super) struct Timings {
    next: AtomicUsize,
    samples: [AtomicU32; WINDOW],
}

impl Default for Timings {
    fn default() -> Self {
        Self {
            next: AtomicUsize::new(0),
            samples: [const { AtomicU32::new(0) }; WINDOW],
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct CallbackTime {
    pub latest_us: f32,
    pub p99_us: f32,
}

impl Timings {
    pub fn record(&self, elapsed: Duration) {
        // Zero marks an unused slot. Each stream has one active writer.
        let ns = elapsed.as_nanos().clamp(1, u32::MAX as u128) as u32;
        let i = self.next.load(Relaxed);
        self.samples[i].store(ns, Relaxed);
        self.next.store((i + 1) % WINDOW, Relaxed);
    }

    pub fn read(&self) -> Option<CallbackTime> {
        // A concurrent callback can advance the rolling window during a read.
        let i = (self.next.load(Relaxed) + WINDOW - 1) % WINDOW;
        let mut data = self.samples.each_ref().map(|v| v.load(Relaxed));
        let latest = data[i];
        let n = data.iter().filter(|v| **v != 0).count();
        if n == 0 || latest == 0 {
            return None;
        }
        // Zeros sort first, followed by the nearest-rank percentile.
        let rank = WINDOW - n + (99 * n).div_ceil(100) - 1;
        let p99 = *data.select_nth_unstable(rank).1;
        Some(CallbackTime {
            latest_us: latest as f32 * 0.001,
            p99_us: p99 as f32 * 0.001,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn percentile_handles_startup_then_expires_old_outliers() {
        let t = Timings::default();
        assert!(t.read().is_none());
        for us in 1..=100 {
            t.record(Duration::from_micros(us));
        }
        let s = t.read().unwrap();
        assert!((s.latest_us - 100.).abs() < 0.001);
        assert!((s.p99_us - 99.).abs() < 0.001);
        for _ in 0..WINDOW {
            t.record(Duration::from_micros(7));
        }
        assert!((t.read().unwrap().p99_us - 7.).abs() < 0.001);
    }
}
