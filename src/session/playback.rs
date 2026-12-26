//! Shared practice actions. The frontend chooses controls and supplies the clock.
use super::{Session, Transport};
use crate::{audio, practice::Practice, Diagnostic, Result};
use std::{ops::RangeInclusive, time::Instant};

#[derive(Clone, Copy)]
pub enum PracticeControl {
    Tempo,
    Beats,
    Click,
    Track,
    Speed,
    Pitch,
}

impl PracticeControl {
    pub fn range(self) -> RangeInclusive<i16> {
        match self {
            Self::Tempo => 30..=300,
            Self::Beats => 1..=16,
            Self::Click | Self::Track => 0..=100,
            Self::Speed => 25..=200,
            Self::Pitch => -12..=12,
        }
    }

    pub fn step(self) -> i16 {
        match self {
            Self::Click | Self::Track | Self::Speed => 5,
            _ => 1,
        }
    }

    pub fn value(self, t: &Transport) -> i16 {
        match self {
            Self::Tempo => t.mix.bpm as i16,
            Self::Beats => t.mix.beats.into(),
            Self::Click => t.mix.click.into(),
            Self::Track => t.mix.track.into(),
            Self::Speed => t.mix.speed.into(),
            Self::Pitch => t.semitones.into(),
        }
    }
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
    fn player(&self) -> Option<&Practice> {
        self.monitor
            .as_ref()
            .map(|m| &m.practice)
            .or_else(|| self.preview.as_ref().map(|p| &p.practice))
    }

    pub fn loop_passes(&self) -> u32 {
        self.player().map_or(0, Practice::loop_passes)
    }

    pub fn is_playing(&self) -> bool {
        self.player().is_some_and(Practice::playing)
    }

    pub fn has_audio_output(&self) -> bool {
        self.player().is_some()
    }

    pub fn can_play(&self) -> bool {
        self.transport.audio().is_some() && (self.is_monitoring() || !self.transport.reamp())
    }

    pub(super) fn sync_practice(&self) {
        if let Some(player) = self.player() {
            self.transport.sync(player);
        }
    }

    pub(super) fn stop_preview(&mut self) {
        if let Some(preview) = self.preview.take() {
            preview.practice.play(false);
            self.transport.cue = preview.practice.position();
            // No callback remains to complete a pending device handoff.
            self.output.finish_pending();
        }
    }

    fn attach_preview(&mut self, mut preview: audio::Preview) -> Result<()> {
        if self.has_audio_output() || !self.can_play() {
            return Err(Diagnostic::InvalidSession.into());
        }
        self.transport.mount(&mut preview.practice)?;
        preview.practice.play(true);
        self.preview = Some(preview);
        Ok(())
    }

    #[cfg(any(test, feature = "offline-monitor"))]
    /// Drive the normal file player with an output clock supplied by the caller.
    pub fn start_preview_offline(&mut self) -> Result<audio::PreviewDriver> {
        let (preview, driver) = audio::PreviewDriver::open(self.format, self.initial_controls());
        self.attach_preview(preview)?;
        Ok(driver)
    }

    /// Temporarily use the existing player for an independent recording
    /// audition. Preserve the backing, playhead and loop in the transport.
    pub fn listen_take(&mut self, track: crate::practice::Track, start: f32) -> Result<()> {
        self.start_take(|player| {
            let start = if start < track.duration() {
                start.max(0.)
            } else {
                0.
            };
            player.load(track)?;
            player.seek(start);
            Ok(())
        })
    }

    pub fn listen_mix(&mut self, source: crate::practice::mixdown::LiveMix) -> Result<()> {
        self.start_take(|player| {
            player.load_mix(Some(source));
            Ok(())
        })
    }

    fn start_take(&mut self, load: impl FnOnce(&mut Practice) -> Result<()>) -> Result<()> {
        if self.transport.decoding()
            || self
                .monitor
                .as_ref()
                .is_some_and(|m| m.practice.recorder.running())
        {
            return Err(Diagnostic::RecordingActive.into());
        }
        self.stop_preview();
        self.transport.cue = self.playback_position();
        let mut preview = if self.monitor.is_none() {
            let device = self
                .outputs
                .get(self.output.index)
                .ok_or(Diagnostic::NoOutput)?;
            Some(audio::Preview::open(
                device,
                self.output.channel * 2,
                self.format,
                self.initial_controls(),
            )?)
        } else {
            None
        };
        let player = if let Some(m) = &mut self.monitor {
            &mut m.practice
        } else {
            &mut preview.as_mut().unwrap().practice
        };
        load(player)?;
        player.update(crate::practice::Mix {
            track: 100,
            ..Default::default()
        });
        player.drums(0);
        player.transpose(0);
        player.play(true);
        self.preview = preview;
        Ok(())
    }

    /// Restore paused, so a preview ending never unexpectedly starts music.
    pub fn finish_take(&mut self, cue: f32) -> Result<()> {
        self.stop_preview();
        self.transport.cue = cue;
        if let Some(m) = &mut self.monitor {
            m.practice.play(false);
            if self.transport.audio().is_none() {
                m.practice.load_mix(None);
            }
            self.transport.mount(&mut m.practice)?;
        }
        Ok(())
    }

    fn toggle_playback(&mut self) -> Result<()> {
        if let Some(monitor) = &self.monitor {
            let player = &monitor.practice;
            player.play(!player.playing());
        } else if self.transport.reamp() {
            return Err(Diagnostic::PlaybackMonitorRequired.into());
        } else if let Some(preview) = &self.preview {
            if preview.practice.playing() {
                self.stop_preview();
            } else {
                // Replay requested before the final device buffer drained.
                preview.practice.play(true);
            }
        } else {
            let device = self
                .outputs
                .get(self.output.index)
                .ok_or(Diagnostic::NoOutput)?;
            let preview = audio::Preview::open(
                device,
                self.output.channel * 2,
                self.format,
                self.initial_controls(),
            )?;
            self.attach_preview(preview)?;
        }
        Ok(())
    }

    /// One step is one BPM, beat or semitone, or five percentage points.
    pub fn adjust_practice(&mut self, control: PracticeControl, steps: i8) {
        self.set_practice(
            control,
            control.value(&self.transport) + i16::from(steps) * control.step(),
        );
    }

    /// Absolute values from graphical controls and numeric entry.
    pub fn set_practice(&mut self, control: PracticeControl, value: i16) {
        use PracticeControl::*;
        let range = control.range();
        let value = value.clamp(*range.start(), *range.end());
        let t = &mut self.transport;
        match control {
            Tempo => {
                t.taps = Default::default();
                t.mix.bpm = value as u16;
            }
            Beats => t.mix.beats = value as u8,
            Click => {
                t.mix.click = value as u8;
                if value > 0 {
                    t.last_click = t.mix.click;
                }
            }
            Track => t.mix.track = value as u8,
            Speed => t.mix.speed = value as u8,
            Pitch => t.semitones = value as i8,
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

    pub fn playback_position(&self) -> f32 {
        self.player().map_or(self.transport.cue, Practice::position)
    }

    fn checked_position(&self, seconds: f32) -> Result<f32> {
        if self.transport.audio().is_none() {
            return Err(Diagnostic::TrackRequired.into());
        }
        if !seconds.is_finite() {
            return Err("Invalid playback position".into());
        }
        Ok(seconds.clamp(0., self.transport.duration()))
    }

    pub fn seek(&self, seconds: f32) -> Result<()> {
        let player = self.player().ok_or(Diagnostic::PlaybackMonitorRequired)?;
        let position = self.checked_position(seconds)?;
        // An explicit seek to EOF parks the playhead there. The next Play
        // starts over, just as it does after reaching the end naturally.
        if position >= self.transport.duration() {
            player.play(false);
        }
        player.seek(position);
        Ok(())
    }

    /// Prepare a cue and A–B loop silently before starting the monitor.
    pub fn cue(&mut self, seconds: f32) -> Result<()> {
        if self.has_audio_output() {
            return self.seek(seconds);
        }
        self.transport.cue = self.checked_position(seconds)?;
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
        if let Some(player) = self.player() {
            player.region(start, end);
            player.update(self.transport.mix);
        }
        Ok(())
    }

    pub fn playback(&mut self, command: Playback) -> Result<()> {
        let t = &self.transport;
        if t.audio().is_none() {
            return Err(Diagnostic::TrackRequired.into());
        }
        let now = self.playback_position();
        match command {
            Playback::Toggle => self.toggle_playback()?,
            Playback::MarkStart => self.set_region(now, 0.)?,
            Playback::MarkEnd if now > t.region_start => self.set_region(t.region_start, now)?,
            Playback::MarkEnd => {}
            Playback::ClearRegion => {
                self.transport.mix.repeat = false;
                self.set_region(0., 0.)?;
            }
            Playback::SeekBy(seconds) => self.cue(now + seconds)?,
        }
        Ok(())
    }
}
