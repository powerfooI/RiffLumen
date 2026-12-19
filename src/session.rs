//! Shared desktop session. A frontend drives this from its control loop,
//! polls device handoffs, and renders its own view of the committed preset.
mod programs;
mod transport;
pub use programs::{Program, SaveOutcome, SaveTarget};
pub use transport::Transport;

use crate::{
    audio::{self, Endpoint, Monitor},
    dsp::db,
    editor::{Dials, Macro},
    preset::Preset,
    Diagnostic, Format, Rack, Result,
};
use std::{
    collections::VecDeque,
    sync::Arc,
    time::{Duration, Instant},
};

/// Symmetric master gain range, with unity at the center of the dial.
pub const MASTER_LIMIT_DB: i32 = 60;

fn monitor_gain(trim_db: f32) -> f32 {
    if trim_db.is_finite() {
        db(trim_db.clamp(-60., 0.))
    } else {
        1.
    }
}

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
    /// Only persist routes whose handoff completed successfully.
    pub fn committed(&self) -> (usize, usize) {
        self.pending
            .map_or((self.index, self.channel), |(i, ch, _)| (i, ch))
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

// Editing and comparison happen entirely on the control thread. Each side
// retains its own save point, including when undo crosses a preset recall.
#[derive(Clone)]
struct Revision {
    board: Preset,
    saved: Arc<Preset>,
}

struct Timeline {
    now: Revision,
    past: VecDeque<Revision>,
    future: Vec<Revision>,
}

impl Timeline {
    fn new(now: Revision) -> Self {
        Self {
            now,
            past: VecDeque::new(),
            future: Vec::new(),
        }
    }

    fn mark_saved(&mut self, name: String, controller: Option<&mut crate::live::Controller>) {
        if let Some(controller) = controller {
            controller.rename(&name);
        }
        self.now.board.name = name;
        let saved = Arc::new(self.now.board.clone());
        let old = &self.now.saved;
        for step in self.past.iter_mut().chain(&mut self.future) {
            if Arc::ptr_eq(&step.saved, old) {
                step.board.name.clone_from(&saved.name);
                step.saved = saved.clone();
            }
        }
        self.now.saved = saved;
    }

    fn commit(&mut self, next: Revision) {
        if self.past.len() == 64 {
            self.past.pop_front();
        }
        self.past.push_back(std::mem::replace(&mut self.now, next));
        self.future.clear();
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
    pub trails: bool,
    edits: Timeline,
    alternate: Option<Timeline>,
    side_b: bool,
    listen_gain: f32,
    pub transport: Transport,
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
            trails: true,
            edits: Timeline::new(Revision {
                saved: Arc::new(board.clone()),
                board,
            }),
            alternate: None,
            side_b: false,
            listen_gain: 1.,
            transport: Transport::default(),
            monitor: None,
            format,
        }
    }
    pub fn board(&self) -> &Preset {
        &self.edits.now.board
    }
    pub fn saved(&self) -> &Preset {
        &self.edits.now.saved
    }
    pub fn dirty(&self) -> bool {
        self.board() != self.saved()
    }
    pub fn mark_saved(&mut self, name: String) {
        self.edits
            .mark_saved(name, self.monitor.as_mut().map(|m| &mut m.controller));
    }
    /// Resume an edited snapshot without modifying its source file or
    /// adding the initial program to the undo stack.
    pub fn resume(&mut self, board: Preset, saved: Preset) -> Result<()> {
        saved.validate()?;
        self.publish(&board)?;
        self.edits = Timeline::new(Revision {
            board,
            saved: Arc::new(saved),
        });
        Ok(())
    }
    pub fn history(&self) -> (usize, usize) {
        (self.edits.past.len(), self.edits.future.len())
    }
    pub fn undo(&mut self) -> Result<()> {
        if let Some(next) = self.edits.past.back().cloned() {
            self.publish(&next.board)?;
            self.edits.past.pop_back();
            self.edits
                .future
                .push(std::mem::replace(&mut self.edits.now, next));
        }
        Ok(())
    }
    pub fn redo(&mut self) -> Result<()> {
        if let Some(next) = self.edits.future.last().cloned() {
            self.publish(&next.board)?;
            self.edits.future.pop();
            self.edits
                .past
                .push_back(std::mem::replace(&mut self.edits.now, next));
        }
        Ok(())
    }

    pub fn alternate(&self) -> Option<&Preset> {
        self.alternate.as_ref().map(|t| &t.now.board)
    }
    pub fn side_b(&self) -> bool {
        self.side_b
    }
    /// The first switch pins the current sound as A and selects a copy for B.
    /// The transport, monitor and master never change ownership.
    pub fn swap_sides(&mut self, trim_db: f32) -> Result<()> {
        if let Some(other) = &self.alternate {
            let next = other.now.board.clone();
            let gain = monitor_gain(trim_db);
            self.publish_with_trim(&next, gain)?;
            self.listen_gain = gain;
            std::mem::swap(&mut self.edits, self.alternate.as_mut().unwrap());
        } else {
            self.listen_trim(trim_db);
            let copy = Timeline::new(self.edits.now.clone());
            self.alternate = Some(std::mem::replace(&mut self.edits, copy));
        }
        self.side_b = !self.side_b;
        Ok(())
    }
    pub fn end_comparison(&mut self) {
        self.alternate = None;
        self.side_b = false;
    }
    /// Attenuation of the monitored instrument only, applied after capture.
    pub fn listen_trim(&mut self, db: f32) {
        self.listen_gain = monitor_gain(db);
        if let Some(m) = &mut self.monitor {
            m.controller.set_listen_gain(self.listen_gain);
        }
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
            if m.practice.take_read_error() {
                return Err(Diagnostic::TrackRead.into());
            }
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
        for route in [&mut self.input, &mut self.output] {
            let (index, channel) = route.committed();
            *route = Selection::new(index, channel);
        }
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

        let controls = audio::Controls::with_listen_gain(self.listen_gain);
        self.update(&controls);
        let mut monitor = audio::start(
            input,
            output,
            (self.input.channel, self.output.channel * 2),
            self.format,
            self.board(),
            controls,
        )?;
        if let Some(track) = self.transport.audio() {
            monitor.practice.load(track.clone())?;
            monitor
                .practice
                .region(self.transport.region_start, self.transport.region_end);
        }
        self.monitor = Some(monitor);
        Ok(())
    }
    pub fn dials(&self) -> Dials {
        Dials::read(self.board())
    }
    fn publish(&mut self, next: &Preset) -> Result<()> {
        self.publish_with_trim(next, self.listen_gain)
    }
    fn publish_with_trim(&mut self, next: &Preset, gain: f32) -> Result<()> {
        next.validate()?;
        if let Some(m) = &mut self.monitor {
            m.controller.submit_with_trim(next, gain)?;
        } else if !next.same_topology(self.board()) && next.pedals().any(|fx| fx.file.is_some()) {
            Rack::prepare(next, self.format)?;
        }
        Ok(())
    }
    pub fn apply(&mut self, next: Preset) -> Result<()> {
        if &next != self.board() {
            self.publish(&next)?;
            self.edits.commit(Revision {
                board: next,
                saved: self.edits.now.saved.clone(),
            });
        }
        Ok(())
    }
    fn switch_tone(&mut self, next: &Preset) -> Result<()> {
        if self.trails && self.alternate.is_none() {
            if let Some(m) = &mut self.monitor {
                return m.controller.recall(next);
            }
        }
        self.publish(next)
    }

    /// Recall only the parameters of a scene. A failed preparation leaves
    /// both the working revision and the saved scenes unchanged.
    pub fn recall_scene(&mut self, slot: usize) -> Result<()> {
        let mut next = self.board().clone();
        next.recall_scene(slot)?;
        if &next != self.board() {
            // Ordinary knob changes can reuse the live graph. If a time
            // processor changes, drain its old state with the outgoing rig.
            let spill = self.board().pedals().zip(next.pedals()).any(|(x, y)| {
                x.enabled && x.kind.has_trail() && (x.enabled != y.enabled || x.values != y.values)
            });
            if spill || !next.same_topology(self.board()) {
                self.switch_tone(&next)?;
            } else {
                self.publish(&next)?;
            }
            self.edits.commit(Revision {
                board: next,
                saved: self.edits.now.saved.clone(),
            });
        }
        Ok(())
    }
    pub fn recall(&mut self, next: Preset) -> Result<()> {
        if &next != self.board() || self.dirty() {
            self.switch_tone(&next)?;
            self.edits.commit(Revision {
                saved: Arc::new(next.clone()),
                board: next,
            });
        }
        self.bypass = false;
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
        let mut next = self.board().clone();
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
            self.transport.sync(&m.practice);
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
    fn save_as_keeps_echo_across_parameter_edits_and_history() {
        use crate::{
            live,
            preset::{Kind, Pedal},
        };
        let format = Format {
            rate: 48000,
            size: 128,
        };
        for change_mix in [false, true] {
            let mut board = Preset::empty("Echo");
            board.lanes[0].push(Pedal::new(Kind::Echo).with(&[50]));
            let (mut controller, mut engine) = live::prepare(&board, format, 1.).unwrap();
            let mut session = Session::new(board, format, 0, vec![], vec![]);
            session.swap_sides(0.).unwrap();
            let mut block = [[0.; 2]; 128];
            block[0] = [0.8; 2];
            engine.process(&mut block, 1., false);
            session
                .edits
                .mark_saved("Copy".into(), Some(&mut controller));
            let mut next = session.board().clone();
            if change_mix {
                next.lanes[0][0].set(0, 49);
            } else {
                next.level_db = -1;
            }
            controller.submit(&next).unwrap();
            session.apply(next).unwrap();
            for _ in 1..=14400 / 128 {
                block.fill([0.; 2]);
                engine.process(&mut block, 1., false);
            }
            let expected = if change_mix { 0.392 } else { 0.4 * db(-1.) };
            assert!((block[14400 % 128][0] - expected).abs() < 1e-6);
            session.undo().unwrap();
            session.mark_saved("Final".into());
            session.redo().unwrap();
            assert_eq!(session.board().name, "Final");
            assert_eq!(session.alternate().unwrap().name, "Echo");
        }
    }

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
    fn pending_route_is_not_restored_as_a_successful_selection() {
        let mut route = Selection::new(2, 3);
        route.select(5, 0, true);
        assert_eq!(route.committed(), (2, 3));
        route.pending.as_mut().unwrap().2 = Instant::now();
        route.apply(|_, _| Ok(())).unwrap();
        assert_eq!(route.committed(), (5, 0));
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
