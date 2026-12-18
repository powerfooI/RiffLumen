//! Keep at most one analysis worker running. Discard late results when a
//! different take is loaded. Never make the monitor wait for a measurement.
use super::{Page, Panel, Preset, Result};
use rifflumen::practice::loudness;
use std::{collections::VecDeque, thread::JoinHandle};

struct Job {
    board: Preset,
    stale: bool,
    thread: JoinHandle<Result<Option<f32>>>,
}

#[derive(Default)]
pub(super) struct Comparison {
    pub enabled: bool,
    pub trim: f32,
    cache: VecDeque<(Preset, Option<f32>)>,
    worker: Option<Job>,
}

impl Comparison {
    pub fn pending(&self) -> bool {
        self.worker.is_some()
    }

    pub fn reset_source(&mut self) {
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

impl Panel {
    pub(super) fn swap(&mut self) -> Result<()> {
        let cmp = &mut self.tools.compare;
        let current = self.session.board();
        let next = self.session.alternate().unwrap_or(current);
        let trim = cmp.correction(next, Some(current)).unwrap_or(cmp.trim);
        self.session.swap_sides(trim)?;
        cmp.trim = trim;
        self.tools.reset_cursor();
        if matches!(self.tools.page, Page::Calibrate | Page::Add) {
            self.tools.back();
        }
        Ok(())
    }

    pub(super) fn poll_match(&mut self) -> Result<()> {
        let cmp = &mut self.tools.compare;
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
                        error = Some(self.lang.match_failed().into());
                        None
                    }
                };
                cmp.cache.push_front((job.board, value));
                cmp.cache.truncate(16);
            }
        }
        let ses = &mut self.session;
        let board = ses.board();
        let other = ses.alternate();
        let wanted = cmp.enabled || self.tools.page == Page::Compare;
        let missing = std::iter::once(board)
            .chain(other)
            .find(|b| cmp.result(b).is_none());
        if wanted && cmp.worker.is_none() {
            if let Some(next) = missing {
                let source = self
                    .tools
                    .audio
                    .clone()
                    .filter(|_| self.tools.track.as_ref().is_some_and(|v| v.1));
                let format = ses.format;
                let preset = next.clone();
                cmp.worker = Some(Job {
                    board: next.clone(),
                    stale: false,
                    thread: std::thread::Builder::new()
                        .name("preset-loudness".into())
                        .spawn(move || loudness::measure(&preset, format, source.as_ref()))?,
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
            cmp.trim = trim;
            ses.listen_trim(trim);
        }
        if let Some(e) = error {
            return Err(e);
        }
        Ok(())
    }
}
