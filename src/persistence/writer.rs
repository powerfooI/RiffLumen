use super::{Snapshot, State, RECOVERY};
use crate::{
    preset::Preset,
    session::{Session, Shelf},
    Result,
};
use std::{
    path::Path,
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

const QUIET: Duration = Duration::from_secs(2);
const MAX_WAIT: Duration = Duration::from_secs(10);

pub(super) struct Writer {
    board: Preset,
    locks: crate::dsp::locks::Locks,
    format: crate::Format,
    saved: Preset,
    source: Option<crate::library::Entry>,
    shelf: Shelf,
    due: Option<(Instant, Instant)>,
    worker: Option<JoinHandle<Result<()>>>,
}

impl Writer {
    pub(super) fn new(session: &Session, shelf: Option<&Shelf>) -> Self {
        Self {
            board: session.board().clone(),
            locks: session.locks(),
            format: session.format(),
            saved: session.saved().clone(),
            source: session.source().cloned(),
            shelf: shelf.cloned().unwrap_or_default(),
            due: None,
            worker: None,
        }
    }

    pub(super) fn pending(&self) -> bool {
        self.due.is_some() || self.worker.is_some()
    }

    // Compare only on user input, never on a meter tick. Browsing the
    // library, moving a cursor or changing a transient filter is not an edit.
    pub(super) fn update_baseline(&mut self, session: &Session, shelf: &Shelf) -> bool {
        let mut changed = self.locks != session.locks() || self.format != session.format();
        self.format = session.format();
        self.locks = session.locks();
        if &self.board != session.board() {
            self.board.clone_from(session.board());
            changed = true;
        }
        if &self.saved != session.saved() {
            self.saved.clone_from(session.saved());
            changed = true;
        }
        if self.source.as_ref() != session.source() {
            self.source = session.source().cloned();
            changed = true;
        }
        if &self.shelf != shelf {
            self.shelf.clone_from(shelf);
            changed = true;
        }
        changed
    }

    pub(super) fn poll(
        &mut self,
        home: &Path,
        p: Snapshot<'_>,
        edited: bool,
        now: Instant,
    ) -> Result<()> {
        if edited && self.update_baseline(p.session, p.shelf) {
            let end = self.due.map_or(now + MAX_WAIT, |(_, end)| end);
            self.due = Some(((now + QUIET).min(end), end));
        }
        if let Some(worker) = &self.worker {
            if !worker.is_finished() {
                return Ok(());
            }
            self.join()?;
        }
        if self.due.is_some_and(|(at, _)| now >= at) {
            self.due = None;
            let snapshot = State::capture(home, p)?;
            let path = home.join(RECOVERY);
            self.worker = Some(
                thread::Builder::new()
                    .name("session-save".into())
                    .spawn(move || snapshot.write(&path))?,
            );
        }
        Ok(())
    }

    pub(super) fn join(&mut self) -> Result<()> {
        if let Some(worker) = self.worker.take() {
            worker.join().map_err(|_| "Session writer stopped")??;
        }
        Ok(())
    }
}

impl Drop for Writer {
    fn drop(&mut self) {
        // Do not release the lock while a worker could still replace the file.
        let _ = self.join();
    }
}
