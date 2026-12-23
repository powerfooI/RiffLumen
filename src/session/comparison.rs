//! Keep at most one analysis worker running. Discard late results when a
//! different take is loaded. Never make the monitor wait for a measurement.
use super::{PreparedTone, Session};
use crate::{practice::loudness, preset::Preset, Diagnostic, Result};
use std::{collections::VecDeque, thread::JoinHandle};

struct Job {
    board: Preset,
    stale: bool,
    thread: JoinHandle<Result<Option<f32>>>,
}

#[derive(Default)]
pub struct Comparison {
    pub enabled: bool,
    pub trim: f32,
    cache: VecDeque<(Preset, Option<f32>)>,
    worker: Option<Job>,
}

impl Comparison {
    pub fn pending(&self) -> bool {
        self.worker.is_some()
    }

    /// Frontends can skip polling the cache while the worker is still busy.
    pub fn ready(&self) -> bool {
        self.worker
            .as_ref()
            .is_some_and(|job| job.thread.is_finished())
    }

    pub(super) fn reset_source(&mut self) {
        self.cache.clear();
        if let Some(job) = &mut self.worker {
            job.stale = true;
        }
    }

    fn result(&self, board: &Preset) -> Option<Option<f32>> {
        self.cache.iter().find(|(b, _)| b == board).map(|(_, v)| *v)
    }

    pub fn level(&self, board: &Preset) -> Option<f32> {
        self.result(board).flatten()
    }

    pub fn correction(&self, board: &Preset, other: Option<&Preset>) -> Option<f32> {
        if !self.enabled {
            return Some(0.);
        }
        let value = self.level(board)?;
        let target = match other {
            Some(second) => self.level(second)?,
            None => -21.,
        };
        Some((target - value).clamp(-60., 0.))
    }
}

impl Session {
    pub fn comparison(&self) -> &Comparison {
        &self.comparison
    }

    pub fn set_matching(&mut self, enabled: bool) {
        self.comparison.enabled = enabled;
        if !enabled && self.comparison.trim != 0. {
            self.listen_trim(0.);
        }
    }

    /// Switch the preset and its measured monitor correction together.
    pub fn swap_sides(&mut self) -> Result<()> {
        self.swap_with(None)
    }

    /// Publish the worker-built graph and the latest matching gain together.
    pub fn swap_prepared(&mut self, tone: PreparedTone) -> Result<()> {
        self.swap_with(Some(tone))
    }

    fn swap_with(&mut self, prepared: Option<PreparedTone>) -> Result<()> {
        let current = self.board();
        let next = self.alternate().unwrap_or(current);
        let cmp = &self.comparison;
        let trim = cmp.correction(next, Some(current)).unwrap_or(cmp.trim);
        self.switch_side(trim, prepared)?;
        self.comparison.trim = trim;
        Ok(())
    }

    /// Poll on the control thread. Request levels for display even with matching off.
    pub fn poll_comparison(&mut self, show_levels: bool) -> Result<()> {
        let cmp = &mut self.comparison;
        let mut error = None;
        if cmp
            .worker
            .as_ref()
            .is_some_and(|job| job.thread.is_finished())
        {
            let job = cmp.worker.take().unwrap();
            let result = job.thread.join();
            if !job.stale {
                let value = match result {
                    Ok(Ok(v)) => v,
                    Ok(Err(e)) => {
                        error = Some(e);
                        None
                    }
                    Err(_) => {
                        error = Some(Diagnostic::AnalysisFailed.into());
                        None
                    }
                };
                cmp.cache.push_front((job.board, value));
                cmp.cache.truncate(16);
            }
        }
        let board = &self.edits.now.board;
        let other = self.alternate.as_ref().map(|t| &t.now.board);
        let wanted = cmp.enabled || show_levels;
        let missing = std::iter::once(board)
            .chain(other)
            .find(|b| cmp.result(b).is_none());
        if wanted && cmp.worker.is_none() {
            if let Some(next) = missing {
                let source = self
                    .transport
                    .audio()
                    .filter(|_| self.transport.reamp())
                    .cloned();
                let format = self.format;
                let locks = self.locks;
                let preset = next.clone();
                cmp.worker = Some(Job {
                    board: next.clone(),
                    stale: false,
                    thread: std::thread::Builder::new()
                        .name("preset-loudness".into())
                        .spawn(move || {
                            loudness::measure_with_locks(&preset, format, source.as_ref(), locks)
                        })?,
                });
            }
        }
        // Keep the last attenuation across quick edits, with no gain increase
        // until we have measured both sides of the new pair.
        let trim = cmp.correction(board, other).unwrap_or_else(|| {
            if missing.is_some() {
                cmp.trim
            } else {
                0.
            }
        });
        if trim != cmp.trim {
            self.listen_trim(trim);
        }
        if let Some(e) = error {
            return Err(e);
        }
        Ok(())
    }
}
