//! Shared desktop session. A frontend drives this from its control loop,
//! polls device handoffs, and renders its own view of the committed preset.
mod comparison;
mod instruments;
mod looper;
mod midi;
mod monitoring;
#[cfg(test)]
mod offline;
mod playback;
mod prepared;
mod programs;
mod routes;
mod setlist;
mod shelf;
mod transport;

pub use comparison::Comparison;
pub use instruments::{
    Instrument, InstrumentTone, Instruments, PreparedInstrument, MAX_INSTRUMENTS,
};
pub use looper::LoopControl;
pub use midi::{MidiChange, MidiController, MidiMode, MidiRecall};
pub use monitoring::{Levels, MonitorStatus};
pub use playback::{Playback, PracticeControl};
pub use prepared::{Audition, HistoryStep, PreparedTone};
pub use programs::{Program, SaveOutcome, SaveTarget};
pub use routes::{default_channel, is_stomp, Selection};
pub use setlist::{absolute_assets, Song, MAX_SONGS};
pub use shelf::Shelf;
pub use transport::Transport;

use crate::{
    audio::{self, Endpoint, Monitor},
    dsp::db,
    editor::{Dials, Edit, Feedback, Global, Macro, Slot},
    library::Entry,
    preset::Preset,
    Format, Rack, Result,
};
use std::{collections::VecDeque, sync::Arc};

/// Symmetric master gain range, with unity at the center of the dial.
pub const MASTER_LIMIT_DB: i32 = 60;

fn monitor_gain(trim_db: f32) -> f32 {
    if trim_db.is_finite() {
        db(trim_db.clamp(-60., 0.))
    } else {
        1.
    }
}

// Editing and comparison happen entirely on the control thread. Each side
// retains its own save point, including when undo crosses a preset recall.
#[derive(Clone)]
struct Revision {
    board: Preset,
    saved: Arc<SavePoint>,
}

struct SavePoint {
    board: Preset,
    source: Option<Entry>,
}

#[derive(PartialEq)]
enum Target {
    Pedal(Slot, usize),
    Global(Global),
}

struct Gesture {
    target: Target,
    original: Revision,
}

struct Timeline {
    now: Revision,
    past: VecDeque<Revision>,
    future: Vec<Revision>,
    gesture: Option<Gesture>,
}

impl Timeline {
    fn new(now: Revision) -> Self {
        Self {
            now,
            past: VecDeque::new(),
            future: Vec::new(),
            gesture: None,
        }
    }

    fn mark_saved(
        &mut self,
        name: String,
        source: Entry,
        controller: Option<&mut crate::live::Controller>,
    ) {
        self.finish_gesture();
        if let Some(controller) = controller {
            controller.rename(&name);
        }
        self.now.board.name = name;
        let saved = Arc::new(SavePoint {
            board: self.now.board.clone(),
            source: Some(source),
        });
        let old = &self.now.saved;
        for step in self.past.iter_mut().chain(&mut self.future) {
            if Arc::ptr_eq(&step.saved, old) {
                step.board.name.clone_from(&saved.board.name);
                step.saved = saved.clone();
            }
        }
        self.now.saved = saved;
    }

    fn finish_gesture(&mut self) {
        if let Some(gesture) = self.gesture.take() {
            if gesture.original.board != self.now.board {
                self.remember(gesture.original);
            }
        }
    }

    fn commit(&mut self, next: Revision) {
        self.finish_gesture();
        let previous = std::mem::replace(&mut self.now, next);
        self.remember(previous);
    }

    fn remember(&mut self, previous: Revision) {
        if self.past.len() == 64 {
            self.past.pop_front();
        }
        self.past.push_back(previous);
        self.future.clear();
    }
}

/// Mutable control-thread state. Modify the session through its commands.
/// A successful command also publishes its changes to any active monitor.
pub struct Session {
    inputs: Vec<Endpoint>,
    outputs: Vec<Endpoint>,
    input: Selection,
    output: Selection,
    db: i32,
    bypass: bool,
    muted: bool,
    trails: bool,
    locks: crate::dsp::locks::Locks,
    edits: Timeline,
    alternate: Option<Timeline>,
    side_b: bool,
    comparison: Comparison,
    transport: Transport,
    monitor: Option<Monitor>,
    preview: Option<audio::Preview>,
    format: Format,
}

// Only infer a factory source for an exact match in a legacy or unlabelled snapshot.
fn factory_source(board: &Preset) -> Option<Entry> {
    let index = crate::preset::FACTORY
        .iter()
        .position(|name| *name == board.name)?;
    (crate::preset::factory(index) == *board).then_some(Entry::Factory(index))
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
            locks: Default::default(),
            edits: Timeline::new(Revision {
                saved: Arc::new(SavePoint {
                    board: board.clone(),
                    source: factory_source(&board),
                }),
                board,
            }),
            alternate: None,
            side_b: false,
            comparison: Comparison::default(),
            transport: Transport::default(),
            monitor: None,
            preview: None,
            format,
        }
    }
    pub fn format(&self) -> Format {
        self.format
    }
    pub fn trails(&self) -> bool {
        self.trails
    }
    pub fn set_trails(&mut self, enabled: bool) {
        self.trails = enabled;
    }
    pub fn board(&self) -> &Preset {
        &self.edits.now.board
    }
    pub fn saved(&self) -> &Preset {
        &self.edits.now.saved.board
    }
    pub fn source(&self) -> Option<&Entry> {
        self.edits.now.saved.source.as_ref()
    }
    pub fn dirty(&self) -> bool {
        self.board() != self.saved()
    }
    fn mark_saved(&mut self, name: String, source: Entry) {
        self.edits.mark_saved(
            name,
            source,
            self.monitor.as_mut().map(|m| &mut m.controller),
        );
    }
    /// Resume an edited snapshot without modifying its source file or
    /// adding the initial program to the undo stack.
    pub fn resume(&mut self, board: Preset, saved: Preset) -> Result<()> {
        self.resume_from(board, saved, None, self.format)
    }
    pub(crate) fn resume_from(
        &mut self,
        board: Preset,
        saved: Preset,
        source: Option<Entry>,
        format: Format,
    ) -> Result<()> {
        saved.validate()?;
        if self.format == format {
            self.publish(&board)?;
        } else {
            if self.is_monitoring() {
                return Err("Cannot resume another format while monitoring".into());
            }
            Rack::prepare(&board, format)?;
            self.stop_preview();
            self.format = format;
            self.comparison.reset_source();
        }
        let source = source.or_else(|| factory_source(&saved));
        self.edits = Timeline::new(Revision {
            board,
            saved: Arc::new(SavePoint {
                board: saved,
                source,
            }),
        });
        Ok(())
    }
    /// Publish each change immediately. A drag occupies one undo step only
    /// after the value has changed. Returning to the start preserves redo.
    pub fn begin_parameter_edit(&mut self, slot: Slot, parameter: usize) {
        self.begin_gesture(Target::Pedal(slot, parameter));
    }

    pub fn begin_global_edit(&mut self, global: Global) {
        self.begin_gesture(Target::Global(global));
    }

    fn begin_gesture(&mut self, target: Target) {
        self.finish_parameter_edit();
        self.edits.gesture = Some(Gesture {
            target,
            original: self.edits.now.clone(),
        });
    }

    pub fn finish_parameter_edit(&mut self) {
        self.edits.finish_gesture();
    }

    pub fn history(&self) -> (usize, usize) {
        (self.edits.past.len(), self.edits.future.len())
    }
    pub fn undo(&mut self) -> Result<()> {
        self.step_history(HistoryStep::Undo, None)
    }
    pub fn redo(&mut self) -> Result<()> {
        self.step_history(HistoryStep::Redo, None)
    }

    pub fn alternate(&self) -> Option<&Preset> {
        self.alternate.as_ref().map(|t| &t.now.board)
    }
    pub fn side_b(&self) -> bool {
        self.side_b
    }
    /// The first switch pins the current sound as A and selects a copy for B.
    /// The transport, monitor and master never change ownership.
    fn switch_side(&mut self, trim_db: f32, prepared: Option<PreparedTone>) -> Result<()> {
        self.finish_parameter_edit();
        if let Some(tone) = prepared {
            if self.alternate() != Some(&tone.board) {
                return Err("Comparison changed during preparation".into());
            }
            self.install_with_trim(tone, false, trim_db)?;
        } else if let Some(other) = self.alternate().cloned() {
            self.publish_with_trim(&other, monitor_gain(trim_db))?;
        }
        if let Some(other) = &mut self.alternate {
            std::mem::swap(&mut self.edits, other);
        } else {
            self.listen_trim(trim_db);
            let copy = Timeline::new(self.edits.now.clone());
            self.alternate = Some(std::mem::replace(&mut self.edits, copy));
        }
        self.side_b = !self.side_b;
        Ok(())
    }
    /// B is still a disposable copy. Equal sounds alone are insufficient:
    /// the sides may have different save points or independent redo history.
    pub fn comparison_is_duplicate(&self) -> bool {
        let Some(other) = &self.alternate else {
            return false;
        };
        let b = if self.side_b { &self.edits } else { other };
        b.past.is_empty()
            && b.future.is_empty()
            && b.gesture.is_none()
            && Arc::ptr_eq(&self.edits.now.saved, &other.now.saved)
            && self.edits.now.board == other.now.board
    }

    pub fn end_comparison(&mut self) {
        // Opening Compare initially selects the fresh B timeline. Retain
        // the original undo stack when exiting without editing the copy.
        let restore_a = self.side_b && self.comparison_is_duplicate();
        if let Some(original) = self.alternate.take() {
            if restore_a {
                self.edits = original;
            }
        }
        self.side_b = false;
    }
    /// Attenuation of the monitored instrument only, applied after capture.
    fn listen_trim(&mut self, db: f32) {
        self.comparison.trim = db;
        if let Some(m) = &mut self.monitor {
            m.controller
                .set_listen_gain(monitor_gain(self.comparison.trim));
        }
    }
    pub fn dials(&self) -> Dials {
        Dials::read(self.board())
    }
    fn publish(&mut self, next: &Preset) -> Result<()> {
        self.publish_with_trim(next, monitor_gain(self.comparison.trim))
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
    /// Commit one control-thread edit through the normal live publication path.
    pub fn edit(&mut self, edit: Edit) -> Result<Feedback> {
        if let Some(g) = &self.edits.gesture {
            let same = match &edit {
                Edit::Parameter {
                    slot, parameter, ..
                }
                | Edit::ParameterPair {
                    slot, parameter, ..
                } => g.target == Target::Pedal(*slot, *parameter),
                Edit::Global(global, _) => g.target == Target::Global(*global),
                _ => false,
            };
            if same {
                let mut next = self.board().clone();
                let feedback = edit.apply_to(&mut next, self.format.rate)?;
                if next == *self.board() {
                    return Ok(Feedback::Unchanged);
                }
                self.publish(&next)?;
                self.edits.now.board = next;
                return Ok(feedback);
            }
        }
        self.edit_many([edit])
    }

    /// Apply a burst of related changes (such as MIDI CCs) to one working copy.
    /// Publish and record one undo step only after all operations succeed.
    /// Return the last non-empty feedback, including a learned CC before its value.
    pub fn edit_many(&mut self, edits: impl IntoIterator<Item = Edit>) -> Result<Feedback> {
        self.finish_parameter_edit();
        let mut edits = edits.into_iter().peekable();
        if edits.peek().is_none() {
            return Ok(Feedback::Unchanged);
        }
        let mut next = self.board().clone();
        let mut feedback = Feedback::None;
        for edit in edits {
            let result = edit.apply_to(&mut next, self.format.rate)?;
            if result != Feedback::None {
                feedback = result;
            }
        }
        if !self.commit_edit(next)? && feedback == Feedback::None {
            return Ok(Feedback::Unchanged);
        }
        Ok(feedback)
    }

    /// Submit a complete candidate, retaining the current save point.
    pub fn apply(&mut self, next: Preset) -> Result<()> {
        self.commit_edit(next).map(|_| ())
    }

    fn commit_edit(&mut self, next: Preset) -> Result<bool> {
        if &next == self.board() {
            return Ok(false);
        }
        self.publish(&next)?;
        self.remember_edit(next);
        Ok(true)
    }

    fn switch_tone(&mut self, next: &Preset) -> Result<()> {
        if self.trails && self.alternate.is_none() {
            if let Some(m) = &mut self.monitor {
                return m.controller.recall(next);
            }
        }
        self.publish(next)
    }

    fn scene_spills(&self, next: &Preset) -> bool {
        self.board().pedals().zip(next.pedals()).any(|(x, y)| {
            x.enabled && x.kind.has_trail() && (x.enabled != y.enabled || x.values != y.values)
        })
    }

    /// Recall only the parameters of a scene. A failed preparation leaves
    /// both the working revision and the saved scenes unchanged.
    pub fn recall_scene(&mut self, slot: usize) -> Result<()> {
        self.finish_parameter_edit();
        let mut next = self.board().clone();
        next.recall_scene(slot)?;
        if &next != self.board() {
            // Ordinary knob changes can reuse the live graph. If a time
            // processor changes, drain its old state with the outgoing rig.
            if self.scene_spills(&next) || !next.same_topology(self.board()) {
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
        let source = factory_source(&next);
        self.recall_from(next, source)
    }

    /// A local file may have the same name and contents as a factory preset.
    pub fn recall_from(&mut self, next: Preset, source: Option<Entry>) -> Result<()> {
        self.finish_parameter_edit();
        if &next != self.board() {
            self.switch_tone(&next)?;
        }
        self.remember_recall(next, source);
        Ok(())
    }

    fn remember_recall(&mut self, next: Preset, source: Option<Entry>) {
        if &next != self.board() || self.dirty() || self.source() != source.as_ref() {
            self.edits.commit(Revision {
                saved: Arc::new(SavePoint {
                    board: next.clone(),
                    source,
                }),
                board: next,
            });
        }
        self.set_bypassed(false);
    }
    /// Performance controls 0–2 drive the graph macros, 3 controls monitoring.
    pub fn change(&mut self, knob: usize, step: Option<i16>) -> Result<()> {
        if knob > 3 {
            return Err("Unknown dial".into());
        }
        if knob == 3 {
            if let Some(n) = step {
                self.set_master_db(self.db.saturating_add(i32::from(n)));
            } else {
                self.set_muted(!self.muted);
            }
            return Ok(());
        }
        let control = [Macro::Drive, Macro::Tone, Macro::Space][knob];
        if step.is_some() || !self.bypass || !control.read(self.board()).1 {
            let delta = step.map(|v| if knob == 0 { v } else { v.saturating_mul(2) });
            self.edit(Edit::Macro { control, delta })?;
        }
        if step.is_none() {
            self.set_bypassed(false);
        }
        Ok(())
    }
}
