//! An independent crash copy. Only one terminal may update a library's
//! session at a time. A normal exit commits the session before cleanup.
use super::{
    library,
    state::{Shelf, RECOVERY},
    Panel, Preset, Result, Settings,
};
use std::{
    fs::{self, File},
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

const QUIET: Duration = Duration::from_secs(2);
const MAX_WAIT: Duration = Duration::from_secs(10);

pub(super) struct Recovery {
    _lock: File,
    board: Preset,
    saved: Preset,
    shelf: Shelf,
    due: Option<(Instant, Instant)>,
    writer: Option<JoinHandle<Result<()>>>,
}

impl Recovery {
    fn lock(s: &Settings) -> Result<Option<File>> {
        library::initialize(&s.home)?;
        let lock = File::options()
            .create(true)
            .truncate(false)
            .write(true)
            .open(s.home.join(".session.lock"))?;
        match lock.try_lock() {
            Ok(()) => Ok(Some(lock)),
            Err(fs::TryLockError::WouldBlock) => Ok(None),
            Err(fs::TryLockError::Error(e)) => Err(e.into()),
        }
    }

    pub fn open(p: &mut Panel, s: &Settings) -> Result<Option<Self>> {
        // Lock before reading. Otherwise a previous owner could commit and
        // release between our read and our lock, leaving us with a stale board.
        // A read-only instance can still load the most recent clean session.
        let lock = Self::lock(s);
        if let Err(err) = p.restore(s) {
            p.message = p.lang.resume_error(p.lang.describe(err.as_ref()));
        }
        let Some(lock) = lock? else {
            p.message = p.lang.session_busy().into();
            return Ok(None);
        };
        if s.home.join(RECOVERY).try_exists()? {
            if s.explicit.board {
                p.message = p.lang.recovery_pending().into();
                return Ok(None);
            }
            p.deck.recovering = true;
        } else if p.tools.protect_session {
            return Ok(None);
        }
        Ok(Some(Self {
            _lock: lock,
            board: p.session.board().clone(),
            saved: p.session.saved().clone(),
            shelf: p.tools.shelf.clone(),
            due: None,
            writer: None,
        }))
    }

    pub fn pending(&self) -> bool {
        self.due.is_some() || self.writer.is_some()
    }

    // Compare only on user input, never on a meter tick. Browsing the
    // library, moving a cursor or changing a transient filter is not an edit.
    fn changed(&mut self, p: &Panel) -> bool {
        self.shelf.filter = p.tools.shelf.filter;
        let mut changed = false;
        if &self.board != p.session.board() {
            self.board.clone_from(p.session.board());
            changed = true;
        }
        if &self.saved != p.session.saved() {
            self.saved.clone_from(p.session.saved());
            changed = true;
        }
        if self.shelf != p.tools.shelf {
            self.shelf.clone_from(&p.tools.shelf);
            changed = true;
        }
        changed
    }

    pub fn poll(&mut self, p: &Panel, s: &Settings, edited: bool, now: Instant) -> Result<()> {
        if p.tools.protect_session {
            return Ok(());
        }
        if edited && self.changed(p) {
            let end = self.due.map_or(now + MAX_WAIT, |(_, end)| end);
            self.due = Some(((now + QUIET).min(end), end));
        }
        if let Some(worker) = &self.writer {
            if !worker.is_finished() {
                return Ok(());
            }
            self.join()?;
        }
        if self.due.is_some_and(|(at, _)| now >= at) {
            self.due = None;
            let snapshot = p.snapshot(s)?;
            let path = s.home.join(RECOVERY);
            let lang = p.lang;
            self.writer = Some(
                thread::Builder::new()
                    .name("session-save".into())
                    .spawn(move || snapshot.write(&path, lang))?,
            );
        }
        Ok(())
    }

    pub fn join(&mut self) -> Result<()> {
        if let Some(worker) = self.writer.take() {
            worker.join().map_err(|_| "Session writer stopped")??;
        }
        Ok(())
    }

    pub fn finish(&mut self, p: &Panel, s: &Settings) -> Result<()> {
        // The final synchronous save supersedes a failed background write.
        let _ = self.join();
        // A protected session was never committed, so keep its recovery file.
        if p.tools.protect_session {
            return Ok(());
        }
        p.remember(s)?;
        discard(s)
    }
}

impl Drop for Recovery {
    fn drop(&mut self) {
        // Do not release the lock while a worker could still replace the file.
        let _ = self.join();
    }
}

pub(super) fn discard(s: &Settings) -> Result<()> {
    match fs::remove_file(s.home.join(RECOVERY)) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        result => Ok(result?),
    }
}

impl Panel {
    pub(super) fn recover(&mut self, s: &Settings) -> Result<()> {
        self.read_session(s, RECOVERY)?;
        if !s.explicit.gain {
            self.session.set_master_db(self.session.master_db().min(0));
        }
        if self.tools.protect_session {
            self.message = self.lang.recovery_read_only().into();
        } else if self.message.is_empty() {
            self.message = self.lang.recovered().into();
        }
        Ok(())
    }
}
