//! Shared desktop session. A frontend drives this from its control loop,
//! polls device handoffs, and renders its own view of the committed preset.
use crate::{
    audio::{self, Endpoint, Monitor},
    dsp::db,
    editor::{Dials, Macro},
    preset::Preset,
    Diagnostic, Format, Rack, Result,
};
use std::time::{Duration, Instant};

/// Symmetric master gain range, with unity at the center of the dial.
pub const MASTER_LIMIT_DB: i32 = 60;

// Ampero II Stomp USB inputs 7/8 carry the dry L/R jacks (manual pp. 61–63).
pub fn is_stomp(name: &str, channels: usize) -> bool {
    channels >= 8 && name.to_ascii_lowercase().contains("ampero ii stomp")
}

pub fn default_channel(input: Option<&Endpoint>) -> usize {
    if input.is_some_and(|d| is_stomp(&d.name, d.channels)) {
        6
    } else {
        0
    }
}

// During rapid key presses, show each selection but open only the last device.
// Keep the working selection around until the new stream is ready.
pub struct Selection {
    pub index: usize,
    pub channel: usize,
    pending: Option<(usize, usize, Instant)>,
}

impl Selection {
    fn new(index: usize, channel: usize) -> Self {
        Self {
            index,
            channel,
            pending: None,
        }
    }

    pub fn select(&mut self, index: usize, channel: usize, live: bool) {
        if self.index == index {
            return;
        }
        if live {
            let (old, original, _) =
                self.pending
                    .unwrap_or((self.index, self.channel, Instant::now()));
            if index == old {
                *self = Self::new(old, original);
                return;
            }
            self.pending = Some((old, original, Instant::now() + Duration::from_millis(180)));
        }
        self.index = index;
        self.channel = channel;
    }

    pub fn pending(&self) -> bool {
        self.pending.is_some()
    }
    fn active_channel(&self) -> usize {
        self.pending.map_or(self.channel, |(_, channel, _)| channel)
    }

    fn apply(&mut self, switch: impl FnOnce(usize, usize) -> Result<()>) -> Result<()> {
        if let Some((old, channel, deadline)) = self.pending {
            if Instant::now() >= deadline {
                self.pending = None;
                if let Err(e) = switch(self.index, self.channel) {
                    *self = Self::new(old, channel);
                    return Err(e);
                }
            }
        }
        Ok(())
    }
}

pub struct Session {
    pub inputs: Vec<Endpoint>,
    pub outputs: Vec<Endpoint>,
    pub input: Selection,
    pub output: Selection,
    pub db: i32,
    pub bypass: bool,
    pub muted: bool,
    board: Preset,
    saved: Preset,
    pub monitor: Option<Monitor>,
    pub format: Format,
}

impl Session {
    pub fn discover(board: Preset, format: Format, db: i32) -> Result<Self> {
        let (inputs, outputs) = audio::devices()?;
        Ok(Self::new(board, format, db, inputs, outputs))
    }
    pub fn new(
        board: Preset,
        format: Format,
        db: i32,
        inputs: Vec<Endpoint>,
        outputs: Vec<Endpoint>,
    ) -> Self {
        // Prefer an audio interface with both input and output over a laptop microphone.
        let (input, output) = inputs
            .iter()
            .enumerate()
            .filter_map(|(i, d)| {
                outputs
                    .iter()
                    .position(|o| o.name == d.name)
                    .map(|o| (i, o))
            })
            .min_by_key(|&(i, _)| !is_stomp(&inputs[i].name, inputs[i].channels))
            .unwrap_or_default();
        Self {
            input: Selection::new(input, default_channel(inputs.get(input))),
            output: Selection::new(output, 0),
            inputs,
            outputs,
            db: db.clamp(-MASTER_LIMIT_DB, MASTER_LIMIT_DB),
            bypass: false,
            muted: false,
            saved: board.clone(),
            board,
            monitor: None,
            format,
        }
    }
    pub fn board(&self) -> &Preset {
        &self.board
    }
    pub fn dirty(&self) -> bool {
        self.board != self.saved
    }
    pub fn mark_saved(&mut self, name: String) {
        self.board.name = name;
        self.saved.clone_from(&self.board);
    }
    /// Reclaim retired graphs and complete delayed route changes. Only the
    /// control thread can wait for device handoff or finalize a recording.
    pub fn poll(&mut self) -> Result<()> {
        if self.monitor.as_ref().is_some_and(Monitor::failed) {
            self.stop()?;
            return Err(Diagnostic::MonitorStopped.into());
        }
        if let Some(m) = &mut self.monitor {
            m.controller.collect();
            m.practice.collect();
            if m.practice.recorder.failed() {
                m.practice.recorder.stop()?;
            }
            self.input
                .apply(|i, ch| {
                    m.switch_input(self.inputs.get(i).ok_or(Diagnostic::InvalidInput)?, ch)
                })
                .map_err(Diagnostic::SwitchInput)?;
            self.output
                .apply(|i, pair| {
                    m.switch_output(
                        self.outputs.get(i).ok_or(Diagnostic::InvalidOutput)?,
                        pair * 2,
                    )
                })
                .map_err(Diagnostic::SwitchOutput)?;
        }
        Ok(())
    }
    fn update(&self, controls: &audio::Controls) {
        let gain = if self.muted { 0. } else { db(self.db as f32) };
        controls.update(gain, self.bypass);
    }

    pub fn stop(&mut self) -> Result<()> {
        self.input.pending = None;
        self.output.pending = None;
        if let Some(mut monitor) = self.monitor.take() {
            if monitor.practice.recorder.running() {
                monitor.practice.recorder.stop()?;
            }
        }
        Ok(())
    }

    pub fn start(&mut self) -> Result<()> {
        if self.monitor.is_some() {
            return Ok(());
        }
        let input = self
            .inputs
            .get(self.input.index)
            .ok_or(Diagnostic::NoInput)?;
        let output = self
            .outputs
            .get(self.output.index)
            .ok_or(Diagnostic::NoOutput)?;

        let controls = audio::Controls::default();
        self.update(&controls);
        let monitor = audio::start(
            input,
            output,
            (self.input.channel, self.output.channel * 2),
            self.format,
            &self.board,
            controls,
        )?;
        self.monitor = Some(monitor);
        Ok(())
    }
    pub fn dials(&self) -> Dials {
        Dials::read(&self.board)
    }
    pub fn apply(&mut self, next: Preset) -> Result<()> {
        next.validate()?;
        if self.monitor.is_none()
            && !next.same_topology(&self.board)
            && next.pedals().any(|fx| fx.file.is_some())
        {
            Rack::prepare(&next, self.format)?;
        }
        if let Some(m) = &mut self.monitor {
            m.controller.submit(&next)?;
        }

        self.board = next;
        Ok(())
    }
    pub fn recall(&mut self, next: Preset) -> Result<()> {
        self.apply(next)?;
        self.bypass = false;
        self.saved.clone_from(&self.board);
        Ok(())
    }
    /// Performance controls 0–2 drive the graph macros, 3 controls monitoring.
    pub fn change(&mut self, knob: usize, step: Option<i16>) -> Result<()> {
        if knob > 3 {
            return Err("Unknown dial".into());
        }
        if knob == 3 {
            if let Some(n) = step {
                self.db = self
                    .db
                    .saturating_add(i32::from(n))
                    .clamp(-MASTER_LIMIT_DB, MASTER_LIMIT_DB);
            } else {
                self.muted = !self.muted;
            }
            return Ok(());
        }
        let control = [Macro::Drive, Macro::Tone, Macro::Space][knob];
        let mut next = self.board.clone();
        if step.is_some() || !self.bypass || !control.read(&next).1 {
            control.change(
                &mut next,
                step.map(|v| if knob == 0 { v } else { v.saturating_mul(2) }),
            )?;
            self.apply(next)?;
        }
        if step.is_none() {
            self.bypass = false;
        }
        Ok(())
    }
    pub fn sync(&self) {
        if let Some(m) = &self.monitor {
            self.update(m.controls());
            m.set_channels(
                self.input.active_channel(),
                self.output.active_channel() * 2,
            );
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rapid_device_changes_skip_intermediate_devices_and_keep_live_channel() {
        let mut input = Selection::new(0, 7);
        input.select(1, 0, true);
        input.select(2, 6, true);
        input.channel = 3;
        assert_eq!(input.active_channel(), 7);
        input.pending.as_mut().unwrap().2 = Instant::now();
        let mut switched = None;
        input
            .apply(|i, ch| {
                switched = Some((i, ch));
                Ok(())
            })
            .unwrap();
        assert_eq!(switched, Some((2, 3)));
        assert_eq!(input.active_channel(), 3);
        input.select(1, 0, true);
        input.select(2, 6, true);
        assert!(input.pending.is_none());
        assert_eq!(input.channel, 3);
    }

    #[test]
    fn failed_device_switch_restores_selection_and_channel() {
        let mut output = Selection::new(1, 2);
        output.select(0, 0, true);
        output.pending.as_mut().unwrap().2 = Instant::now();
        assert!(output.apply(|_, _| Err("offline".into())).is_err());
        assert!(output.pending.is_none());
        assert_eq!((output.index, output.channel), (1, 2));
    }
}
