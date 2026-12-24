//! Build an immutable preset and its DSP graph together on a worker. Only the
//! control thread can publish the result to the monitor or change the timeline.
use super::{monitor_gain, Revision, Session};
use crate::{library::Entry, preset::Preset, Format, Rack, Result};

/// Which end of the timeline to prepare before moving its cursor.
#[derive(Clone, Copy)]
pub enum HistoryStep {
    Undo,
    Redo,
}

pub struct PreparedTone {
    pub(super) board: Preset,
    rack: Rack,
}

impl PreparedTone {
    pub fn new(board: Preset, format: Format) -> Result<Self> {
        let rack = Rack::prepare(&board, format)?;
        Ok(Self { board, rack })
    }
}

/// A temporary sound with a prebuilt return path. No history or save point is
/// touched until the listener accepts. The frontend keeps edits modal meanwhile.
#[must_use]
pub struct Audition {
    original: PreparedTone,
    candidate: Preset,
}

impl Session {
    /// Publish a validated format only for the board used by the worker.
    /// Live streams own fixed-size buffers and cannot be resized in place.
    pub fn apply_format(&mut self, prepared: PreparedTone) -> Result<()> {
        if self.is_monitoring() {
            return Err("Stop monitoring before changing the audio format".into());
        }
        if &prepared.board != self.board() {
            return Err("Preset changed during format preparation".into());
        }
        self.stop_preview();
        self.format = prepared.rack.format();
        self.comparison.reset_source();
        Ok(())
    }

    fn install(&mut self, tone: PreparedTone, recall: bool) -> Result<Preset> {
        self.install_with_trim(tone, recall, self.comparison.trim)
    }

    pub(super) fn install_with_trim(
        &mut self,
        tone: PreparedTone,
        recall: bool,
        trim_db: f32,
    ) -> Result<Preset> {
        if tone.rack.format() != self.format {
            return Err("Audio format changed".into());
        }
        if let Some(m) = &mut self.monitor {
            m.controller.install(
                &tone.board,
                tone.rack,
                monitor_gain(trim_db),
                recall && self.trails && self.alternate.is_none(),
                self.locks,
            );
        }
        Ok(tone.board)
    }

    pub(super) fn remember_edit(&mut self, board: Preset) {
        if &board != self.board() {
            self.edits.commit(Revision {
                board,
                saved: self.edits.now.saved.clone(),
            });
        }
    }

    pub fn apply_prepared(&mut self, tone: PreparedTone) -> Result<()> {
        self.finish_parameter_edit();
        let board = self.install(tone, false)?;
        self.remember_edit(board);
        Ok(())
    }

    pub fn recall_prepared(&mut self, tone: PreparedTone, source: Option<Entry>) -> Result<()> {
        self.finish_parameter_edit();
        let board = if &tone.board == self.board() {
            tone.board
        } else {
            self.install(tone, true)?
        };
        self.remember_recall(board, source);
        Ok(())
    }

    /// The worker already prepared this entire graph. Validate before updating
    /// the session and send the graph and instrument settings in a single edit.
    pub(super) fn recall_instrument(
        &mut self,
        tone: PreparedTone,
        source: Option<Entry>,
        locks: crate::dsp::locks::Locks,
    ) -> Result<()> {
        if tone.rack.format() != self.format {
            return Err("Audio format changed".into());
        }
        locks.validate()?;
        self.finish_parameter_edit();
        if locks != self.locks {
            self.comparison.reset_source();
            self.locks = locks;
        }
        let board = self.install(tone, true)?;
        self.remember_recall(board, source);
        Ok(())
    }

    /// Ordinary knob updates reuse the current graph, even on a board with
    /// external files. Only a graph rebuild can require disk access.
    pub fn needs_asset_reload(&self, next: &Preset) -> bool {
        next.pedals().any(|fx| fx.file.is_some())
            && (!next.same_topology(self.board()) || next.name != self.board().name)
    }

    pub fn history_target(&self, step: HistoryStep) -> Option<&Preset> {
        match step {
            HistoryStep::Undo => self.edits.past.back(),
            HistoryStep::Redo => self.edits.future.last(),
        }
        .map(|rev| &rev.board)
    }

    /// Recheck a worker's target before publishing. A failed load must never
    /// consume the history entry or lose its original save point.
    pub fn step_history(
        &mut self,
        step: HistoryStep,
        prepared: Option<PreparedTone>,
    ) -> Result<()> {
        self.finish_parameter_edit();
        if let Some(tone) = prepared {
            if self.history_target(step) != Some(&tone.board) {
                return Err("History changed during preparation".into());
            }
            self.install(tone, false)?;
        } else if let Some(next) = self.history_target(step).cloned() {
            self.publish(&next)?;
        } else {
            return Ok(());
        }
        let edits = &mut self.edits;
        match step {
            HistoryStep::Undo => {
                let next = edits.past.pop_back().unwrap();
                edits.future.push(std::mem::replace(&mut edits.now, next));
            }
            HistoryStep::Redo => {
                let next = edits.future.pop().unwrap();
                edits
                    .past
                    .push_back(std::mem::replace(&mut edits.now, next));
            }
        }
        Ok(())
    }

    /// A scene only needs a worker if recalling it would reopen assets. Keep
    /// ordinary parameter changes on the live graph so their tails continue.
    pub fn scene_to_prepare(&self, slot: usize) -> Result<Option<Preset>> {
        if !self.board().pedals().any(|fx| fx.file.is_some()) {
            return Ok(None);
        }
        let mut next = self.board().clone();
        next.recall_scene(slot)?;
        let spills = self.is_monitoring()
            && self.trails
            && self.alternate.is_none()
            && self.scene_spills(&next);
        Ok((!next.same_topology(self.board()) || spills).then_some(next))
    }

    pub fn recall_prepared_scene(&mut self, slot: usize, tone: PreparedTone) -> Result<()> {
        let mut expected = self.board().clone();
        expected.recall_scene(slot)?;
        if expected != tone.board {
            return Err("Scene changed during preparation".into());
        }
        self.finish_parameter_edit();
        let board = self.install(tone, true)?;
        self.remember_edit(board);
        Ok(())
    }

    pub fn audition(&mut self, original: PreparedTone, preview: PreparedTone) -> Result<Audition> {
        self.audition_at(original, preview, self.comparison.trim)
    }

    pub fn audition_at(
        &mut self,
        original: PreparedTone,
        preview: PreparedTone,
        trim: f32,
    ) -> Result<Audition> {
        if &original.board != self.board() || original.rack.format() != self.format {
            return Err("Preset changed before audition".into());
        }
        self.finish_parameter_edit();
        let candidate = self.install_with_trim(preview, false, trim.clamp(-60., 0.))?;
        Ok(Audition {
            original,
            candidate,
        })
    }

    /// Keep the initial return rack and history while cycling through prepared candidates.
    pub fn replace_audition(
        &mut self,
        current: &mut Audition,
        next: PreparedTone,
        trim: f32,
    ) -> Result<()> {
        if &current.original.board != self.board() {
            return Err("Preset changed during audition".into());
        }
        current.candidate = self.install_with_trim(next, false, trim.clamp(-60., 0.))?;
        Ok(())
    }

    pub fn finish_audition(&mut self, preview: Audition, keep: bool) -> Result<()> {
        if &preview.original.board != self.board() {
            return Err("Preset changed during audition".into());
        }
        if keep {
            self.remember_edit(preview.candidate);
            self.listen_trim(self.comparison.trim);
        } else if self.is_monitoring() {
            self.install(preview.original, false)?;
        }
        Ok(())
    }
}
