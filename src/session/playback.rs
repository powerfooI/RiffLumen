//! Shared practice actions. The frontend chooses controls and supplies the clock.
use super::Session;
use crate::{Diagnostic, Result};
use std::time::Instant;

#[derive(Clone, Copy)]
pub enum PracticeControl {
    Tempo,
    Beats,
    Click,
    Track,
    Speed,
    Pitch,
}

#[derive(Clone, Copy)]
pub enum Playback {
    Toggle,
    MarkStart,
    MarkEnd,
    ClearRegion,
    SeekBy(f32),
}

impl Session {
    pub(super) fn sync_practice(&self) {
        if let Some(m) = &self.monitor {
            self.transport.sync(&m.practice);
        }
    }

    /// One step is one BPM, beat or semitone, or five percentage points.
    pub fn adjust_practice(&mut self, control: PracticeControl, steps: i8) {
        use PracticeControl::*;
        let t = &mut self.transport;
        let d = i16::from(steps);
        let m = &mut t.mix;
        match control {
            Tempo => m.bpm = (m.bpm as i16 + d).clamp(30, 300) as u16,
            Beats => m.beats = (i16::from(m.beats) + d).clamp(1, 16) as u8,
            Click => {
                m.click = (i16::from(m.click) + d * 5).clamp(0, 100) as u8;
                if m.click > 0 {
                    t.last_click = m.click;
                }
            }
            Track => m.track = (i16::from(m.track) + d * 5).clamp(0, 100) as u8,
            Speed => m.speed = (i16::from(m.speed) + d * 5).clamp(25, 200) as u8,
            Pitch => t.semitones = t.semitones.saturating_add(steps).clamp(-12, 12),
        }
        self.sync_practice();
    }

    pub fn toggle_metronome(&mut self) {
        let t = &mut self.transport;
        t.mix.click = if t.mix.click > 0 {
            0
        } else if t.last_click > 0 {
            t.last_click
        } else {
            25
        };
        self.sync_practice();
    }

    pub fn tap_tempo(&mut self, now: Instant) {
        self.transport.tap(now);
        self.sync_practice();
    }

    pub fn toggle_repeat(&mut self) {
        self.transport.mix.repeat = !self.transport.mix.repeat;
        self.sync_practice();
    }

    pub fn toggle_tuner(&mut self) {
        if !self.transport.mix.tuner {
            if let Some(monitor) = &mut self.monitor {
                monitor.practice.tuner.reset();
            }
        }
        self.transport.mix.tuner = !self.transport.mix.tuner;
        self.sync_practice();
    }

    pub fn reamp_last_take(&mut self) -> Result<()> {
        let take = self
            .transport
            .last_take
            .clone()
            .ok_or(Diagnostic::TakeRequired)?;
        if self
            .monitor
            .as_ref()
            .is_some_and(|m| m.practice.recorder.running())
        {
            return Err(Diagnostic::RecordingActive.into());
        }
        self.transport.load(take, true)
    }

    pub fn seek(&self, seconds: f32) -> Result<()> {
        let m = self
            .monitor
            .as_ref()
            .ok_or(Diagnostic::PlaybackMonitorRequired)?;
        if self.transport.audio().is_none() {
            return Err(Diagnostic::TrackRequired.into());
        }
        if !seconds.is_finite() {
            return Err("Invalid playback position".into());
        }
        m.practice
            .seek(seconds.clamp(0., self.transport.duration()));
        Ok(())
    }

    /// End zero leaves the region open. Only a complete interval enables repeat.
    pub fn set_region(&mut self, start: f32, end: f32) -> Result<()> {
        if !start.is_finite()
            || !end.is_finite()
            || start < 0.
            || (end != 0. && end <= start)
            || (self.transport.audio().is_some() && start.max(end) > self.transport.duration())
        {
            return Err("Invalid loop region".into());
        }
        let t = &mut self.transport;
        t.region_start = start;
        t.region_end = end;
        if end > start {
            t.mix.repeat = true;
        }
        if let Some(m) = &self.monitor {
            m.practice.region(start, end);
            m.practice.update(t.mix);
        }
        Ok(())
    }

    pub fn playback(&mut self, command: Playback) -> Result<()> {
        let player = &self
            .monitor
            .as_ref()
            .ok_or(Diagnostic::PlaybackMonitorRequired)?
            .practice;
        let t = &self.transport;
        if t.audio().is_none() {
            return Err(Diagnostic::TrackRequired.into());
        }
        let now = player.position();
        match command {
            Playback::Toggle => player.play(!player.playing()),
            Playback::MarkStart => self.set_region(now, 0.)?,
            Playback::MarkEnd if now > t.region_start => self.set_region(t.region_start, now)?,
            Playback::MarkEnd => {}
            Playback::ClearRegion => {
                self.transport.mix.repeat = false;
                self.set_region(0., 0.)?;
            }
            Playback::SeekBy(seconds) => self.seek(now + seconds)?,
        }
        Ok(())
    }
}
