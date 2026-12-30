//! Directory scans are independent of this single background preparation job.
//! A job owns copies of its inputs. The UI can invalidate it while it runs.
use super::*;
use rifflumen::session::PreparedTone;
use std::thread::{self, JoinHandle};

type Completion = Box<dyn FnOnce(&mut Rig) -> Result<()> + Send>;

pub(super) struct Job {
    task: JoinHandle<Result<Completion>>,
    stale: bool,
    pub(super) midi_recall: bool,
}

impl Rig {
    pub fn loading(&self) -> bool {
        self.job.is_some()
    }
    pub(super) fn cancel_load(&mut self) {
        self.matching.stop_capture();
        self.hub.render_progress = None;
        if let Some(job) = &mut self.job {
            job.stale = true;
        }
    }
    pub(super) fn prepare<T: Send + 'static>(
        &mut self,
        work: impl FnOnce(Format) -> Result<T> + Send + 'static,
        apply: impl FnOnce(&mut Self, T) -> Result<()> + Send + 'static,
    ) -> Result<()> {
        if self.loading() {
            return Err(self.text("Still preparing audio.", "正在准备音频。").into());
        }
        let format = self.session.format();
        let task = thread::Builder::new()
            .name("desktop-prepare".into())
            .spawn(move || {
                let value = work(format)?;
                Ok(Box::new(move |r: &mut Rig| apply(r, value)) as Completion)
            })?;
        self.job = Some(Job {
            task,
            stale: false,
            midi_recall: false,
        });
        Ok(())
    }
    pub fn poll_library(&mut self) -> Result<bool> {
        let scanned = self.poll_index()?;
        let preview = self.poll_preview()?;
        let progress = self.matching.poll_capture() || self.poll_listening()? || self.poll_render();
        if !self.job.as_ref().is_some_and(|job| job.task.is_finished()) {
            return Ok(scanned || progress || preview);
        }
        let job = self.job.take().unwrap();
        self.matching.stop_capture();
        self.hub.probing = false;
        self.hub.render_progress = None;
        let result = job
            .task
            .join()
            .unwrap_or_else(|_| Err("Audio preparation stopped".into()));
        if job.stale {
            if job.midi_recall {
                self.discard_recall_controls()?;
            }
            return Ok(true);
        }
        if let Err(error) = result.and_then(|finish| finish(self)) {
            if job.midi_recall {
                self.discard_recall_controls()?;
            }
            return Err(error);
        }
        self.schedule_levels(false);
        self.checkpoint(true)?;
        Ok(true)
    }
    pub(super) fn load_preset(&mut self, path: PathBuf) -> Result<()> {
        self.prepare(
            move |format| {
                let tone = PreparedTone::new(library::load(&path)?, format)?;
                Ok((tone, Entry::File(path)))
            },
            |r, (tone, entry)| {
                r.session.recall_prepared(tone, Some(entry.clone()))?;
                r.recall_entry(Some(entry));
                Ok(())
            },
        )
    }
    fn restore_selection(&mut self) {
        if self
            .selected
            .is_none_or(|slot| slot.pedal(self.session.board()).is_none())
        {
            self.select_first();
        }
        if matches!(
            self.page,
            Page::Replace(_) | Page::Asset(..) | Page::Routing
        ) {
            self.set_page(Page::Parameters);
        }
    }

    pub(super) fn history_step(&mut self, step: HistoryStep) -> Result<()> {
        let Some(next) = self.session.history_target(step) else {
            return Ok(());
        };
        if self.session.needs_asset_reload(next) {
            let board = next.clone();
            self.prepare(
                move |format| PreparedTone::new(board, format),
                move |r, tone| {
                    r.session.step_history(step, Some(tone))?;
                    r.restore_selection();
                    Ok(())
                },
            )
        } else {
            self.session.step_history(step, None)?;
            self.restore_selection();
            Ok(())
        }
    }

    /// Move, duplicate, remove, reset or change a prepared parameter. Selection
    /// follows a successful edit and stays put on failure or cancellation.
    pub(super) fn alter_chain(
        &mut self,
        edits: impl IntoIterator<Item = Edit>,
        selected: Slot,
    ) -> Result<()> {
        let mut next = self.session.board().clone();
        for edit in edits {
            edit.apply_to(&mut next, self.session.format().rate)?;
        }
        let select = move |r: &mut Self| {
            r.selected = Some(selected);
            if r.page != Page::Midi {
                r.set_page(Page::Parameters);
            }
            r.restore_selection();
        };
        if self.session.needs_asset_reload(&next) {
            self.prepare(
                move |format| PreparedTone::new(next, format),
                move |r, tone| {
                    r.session.apply_prepared(tone)?;
                    select(r);
                    Ok(())
                },
            )
        } else {
            self.session.apply(next)?;
            select(self);
            Ok(())
        }
    }
}
