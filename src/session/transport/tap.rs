//! A pedal mapped to H and a pointer press both supply monotonic instants.
use std::{collections::VecDeque, time::Instant};

#[derive(Default)]
pub(in crate::session) struct Taps {
    last: Option<Instant>,
    intervals: VecDeque<f64>,
    candidate: Option<f64>,
}

impl Taps {
    pub(super) fn press(&mut self, now: Instant) -> Option<u16> {
        let Some(last) = self.last else {
            self.last = Some(now);
            return None;
        };
        let dt = now.saturating_duration_since(last).as_secs_f64();
        // Bounce must not move the origin of the next real interval.
        if dt < 0.18 {
            return None;
        }
        self.last = Some(now);
        if dt > 2. {
            self.intervals.clear();
            self.candidate = None;
            return None;
        }

        // Reject one missed/extra beat, but accept a deliberate change after
        // two consistent intervals at the new speed.
        if !self.intervals.is_empty() && (dt / self.average() - 1.).abs() > 0.22 {
            let previous = self.candidate.replace(dt)?;
            if (dt / previous - 1.).abs() > 0.15 {
                return None;
            }
            self.intervals.clear();
            self.intervals.push_back(previous);
        }
        self.candidate = None;
        if self.intervals.len() == 6 {
            self.intervals.pop_front();
        }
        self.intervals.push_back(dt);
        Some((60. / self.average()).round().clamp(30., 300.) as u16)
    }

    fn average(&self) -> f64 {
        self.intervals.iter().sum::<f64>() / self.intervals.len() as f64
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn tapper() -> impl FnMut(u64) -> Option<u16> {
        let start = Instant::now();
        let mut taps = Taps::default();
        move |ms| taps.press(start + Duration::from_millis(ms))
    }

    #[test]
    fn timing_jitter_averages_out_over_six_intervals() {
        let mut tap = tapper();
        assert_eq!(tap(0), None);
        assert_eq!(tap(500), Some(120));
        for t in [1020, 1480, 2000, 2520, 2980, 3500] {
            assert!((117..=123).contains(&tap(t).unwrap()));
        }
        assert_eq!(tap(4020), Some(120));
    }

    #[test]
    fn ignores_bounces_and_missed_beats_then_locks_onto_a_new_tempo() {
        let mut tap = tapper();
        for (t, expected) in [
            (0, None),
            (500, Some(120)),
            (540, None),
            (1000, Some(120)),
            (2000, None),
            (2500, Some(120)),
            (3250, None),
            (4000, Some(80)),
            (6100, None),
            (6300, Some(300)),
            (9000, None),
            (11000, Some(30)),
        ] {
            assert_eq!(tap(t), expected);
        }
    }
}
