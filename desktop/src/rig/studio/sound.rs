//! Guidance for the setup page, derived from the same peak snapshots as the meters.
use super::*;
use rifflumen::session::Levels;
use std::time::Duration;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Sound {
    Recovering,
    Disconnected,
    Input,
    Output,
    Format,
    Ready,
    Muted,
    Quiet,
    Hot,
    Weak,
    Blocked,
    Limiting,
    Bypass,
    Signal,
}

#[derive(Default)]
pub(super) struct Signals {
    input: Option<Instant>,
    hot: Option<Instant>,
    healthy: Option<Instant>,
    output: Option<Instant>,
    limiting: Option<Instant>,
}

impl Signals {
    fn at(&self, now: Instant) -> Sound {
        // Hold the result between plucks. Don't mistake a backing track
        // alone for a working instrument route.
        let recent = |t: Option<Instant>| {
            t.is_some_and(|t| now.saturating_duration_since(t) < Duration::from_secs(2))
        };
        if recent(self.hot) {
            Sound::Hot
        } else if recent(self.limiting) {
            Sound::Limiting
        } else if !recent(self.input) {
            Sound::Quiet
        } else if !recent(self.healthy) {
            Sound::Weak
        } else if !recent(self.output) {
            Sound::Blocked
        } else {
            Sound::Signal
        }
    }

    fn observe(&mut self, levels: Levels, now: Instant) {
        if levels.input >= 0.98 {
            self.hot = Some(now);
        }
        if levels.input >= 0.01 {
            self.healthy = Some(now);
        }
        if levels.input >= 0.001 {
            self.input = Some(now);
        }
        if levels.protected >= 0.001 {
            self.output = Some(now);
        }
        if levels.limiting {
            self.limiting = Some(now);
        }
    }
}

impl Rig {
    pub fn observe_setup(&mut self, levels: Option<Levels>) -> bool {
        if self.page != Page::Hub(Panel::Setup) || !self.session.is_monitoring() {
            if self.hub.last_signal.take().is_some() {
                self.hub.signals = Signals::default();
            }
            return false;
        }
        if let Some(levels) = levels {
            let now = Instant::now();
            self.hub.signals.observe(levels, now);
            let state = self.hub.signals.at(now);
            return self.hub.last_signal.replace(state) != Some(state);
        }
        false
    }

    pub fn sound_status(&self) -> Sound {
        let s = &self.session;
        if self.hub.recovering() {
            return Sound::Recovering;
        }
        if !s.is_monitoring() {
            if self.hub.watch.exhausted {
                return Sound::Disconnected;
            }
            let Some(input) = s.inputs().get(s.input().index) else {
                return Sound::Input;
            };
            let Some(output) = s.outputs().get(s.output().index) else {
                return Sound::Output;
            };
            return if [input, output]
                .iter()
                .any(|d| d.supports(s.format()) == Some(false))
            {
                Sound::Format
            } else {
                Sound::Ready
            };
        }
        if s.muted() {
            return Sound::Muted;
        }
        match self.hub.signals.at(Instant::now()) {
            Sound::Signal if s.bypassed() => Sound::Bypass,
            state => state,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn backing_alone_is_not_input_and_hints_hold_between_notes() {
        let mut meter = Signals::default();
        let t = Instant::now();
        let mut peaks = Levels {
            input: 0.,
            output: 0.1,
            protected: 0.1,
            reduction_db: 0.,
            limiting: false,
        };
        meter.observe(peaks, t);
        assert_eq!(meter.at(t), Sound::Quiet);
        let t = t + Duration::from_secs(3);
        peaks.input = 0.01;
        peaks.protected = 0.;
        meter.observe(peaks, t);
        assert_eq!(meter.at(t), Sound::Blocked);
        peaks.protected = 0.1;
        meter.observe(peaks, t);
        assert_eq!(meter.at(t + Duration::from_secs(1)), Sound::Signal);
        peaks.limiting = true;
        meter.observe(peaks, t);
        assert_eq!(meter.at(t), Sound::Limiting);
        let t = t + Duration::from_secs(2);
        assert_eq!(meter.at(t), Sound::Quiet);
        peaks.limiting = false;
        peaks.input = 0.005;
        meter.observe(peaks, t);
        assert_eq!(meter.at(t), Sound::Weak);
        peaks.input = 0.99;
        meter.observe(peaks, t);
        assert_eq!(meter.at(t), Sound::Hot);
        assert_eq!(meter.at(t + Duration::from_secs(2)), Sound::Quiet);
    }
}
