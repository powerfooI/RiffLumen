//! Per-library desktop session storage. Open on the control thread before
//! starting monitoring. Only the lock holder can resolve or replace a copy.
mod state;
mod writer;

use crate::{
    i18n::Language,
    library,
    session::{Session, Shelf},
    Result,
};
use state::State;
use std::{
    fs::{self, File},
    path::{Path, PathBuf},
    time::Instant,
};
use writer::Writer;

const FILE: &str = "session.json";
const RECOVERY: &str = "recovery.json";

/// Explicit startup options take precedence over stored values.
#[derive(Default, Clone, Copy)]
pub struct Overrides {
    pub board: bool,
    pub language: bool,
    pub gain: bool,
    pub rate: bool,
    pub buffer: bool,
}

/// Borrow the active values. Only an actual checkpoint builds an owned snapshot.
#[derive(Clone, Copy)]
pub struct Snapshot<'a> {
    pub session: &'a Session,
    pub shelf: &'a Shelf,
    pub language: Language,
    pub compact: bool,
}

/// The session itself has already been updated when these values are returned.
pub struct Restored {
    pub shelf: Shelf,
    pub language: Option<Language>,
    pub compact: bool,
    pub route_missing: bool,
}

#[derive(Debug)]
pub enum Access {
    Writable,
    /// A failed normal load protects both files even after a successful recovery.
    RecoveryPending {
        read_only: bool,
    },
    Protected,
    Busy,
    Deferred,
    Unavailable(Box<dyn std::error::Error + Send + Sync>),
}

pub struct Store {
    home: PathBuf,
    explicit: Overrides,
    access: Access,
    // Drop the worker before releasing the lock, even on early return.
    writer: Option<Writer>,
    _lock: Option<File>,
}

fn lock(home: &Path) -> Result<Option<File>> {
    library::initialize(home)?;
    let file = File::options()
        .create(true)
        .truncate(false)
        .write(true)
        .open(home.join(".session.lock"))?;
    match file.try_lock() {
        Ok(()) => Ok(Some(file)),
        Err(fs::TryLockError::WouldBlock) => Ok(None),
        Err(fs::TryLockError::Error(e)) => Err(e.into()),
    }
}

impl Store {
    /// Lock before loading so a new owner sees the previous owner's final save.
    /// Even after a load error, inspect access for a recoverable crash copy.
    pub fn open(
        home: &Path,
        session: &mut Session,
        explicit: Overrides,
    ) -> (Self, Result<Option<Restored>>) {
        let guard = lock(home);
        let restored = State::read(home, FILE, session, explicit);
        if restored.is_err() && !explicit.gain && !session.is_monitoring() {
            session.set_master_db(session.master_db().min(0));
        }
        let mut store = Self {
            home: home.to_owned(),
            explicit,
            access: Access::Protected,
            writer: None,
            _lock: None,
        };
        store.access = match guard {
            Err(e) => Access::Unavailable(e),
            Ok(None) => Access::Busy,
            Ok(Some(file)) => match home.join(RECOVERY).try_exists() {
                Err(e) => Access::Unavailable(e.into()),
                Ok(true) if explicit.board => Access::Deferred,
                Ok(true) => {
                    store._lock = Some(file);
                    Access::RecoveryPending {
                        read_only: restored.is_err(),
                    }
                }
                Ok(false) if restored.is_err() => Access::Protected,
                Ok(false) => {
                    store._lock = Some(file);
                    Access::Writable
                }
            },
        };
        if matches!(
            store.access,
            Access::Writable | Access::RecoveryPending { read_only: false }
        ) {
            let shelf = restored
                .as_ref()
                .ok()
                .and_then(Option::as_ref)
                .map(|r| &r.shelf);
            store.writer = Some(Writer::new(session, shelf));
        }
        (store, restored)
    }

    pub fn access(&self) -> &Access {
        &self.access
    }

    pub fn needs_recovery(&self) -> bool {
        matches!(self.access, Access::RecoveryPending { .. })
    }

    /// Nothing can be written while the prompt is unresolved.
    pub fn recover(&mut self, session: &mut Session) -> Result<Restored> {
        if !self.needs_recovery() {
            return Err("No recovery pending".into());
        }
        let restored = State::read(&self.home, RECOVERY, session, self.explicit)?
            .ok_or("Missing recovery file")?;
        if !self.explicit.gain {
            session.set_master_db(session.master_db().min(0));
        }
        // The first edit may return to exactly the last clean session.
        if let Some(writer) = &mut self.writer {
            writer.update_baseline(session, &restored.shelf);
        }
        self.resolved();
        Ok(restored)
    }

    pub fn discard(&mut self) -> Result<()> {
        if !self.needs_recovery() {
            return Err("No recovery pending".into());
        }
        self.remove_copy()?;
        self.resolved();
        Ok(())
    }

    fn resolved(&mut self) {
        self.access = if self.writer.is_some() {
            Access::Writable
        } else {
            Access::Protected
        };
    }

    fn remove_copy(&self) -> Result<()> {
        match fs::remove_file(self.home.join(RECOVERY)) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            result => Ok(result?),
        }
    }

    pub fn pending(&self) -> bool {
        self.writer.as_ref().is_some_and(Writer::pending)
    }

    /// Call while work is pending, including when audio is stopped.
    pub fn poll(&mut self, snapshot: Snapshot<'_>, edited: bool, now: Instant) -> Result<()> {
        if let (Access::Writable, Some(writer)) = (&self.access, &mut self.writer) {
            writer.poll(&self.home, snapshot, edited, now)?;
        }
        Ok(())
    }

    /// Commit the clean session before retiring its crash copy. Dropping
    /// without finishing only drains an in-flight worker and releases the lock.
    pub fn finish(mut self, snapshot: Snapshot<'_>) -> Result<()> {
        if let (Access::Writable, Some(writer)) = (&self.access, &mut self.writer) {
            // The synchronous save supersedes a failed background write.
            let _ = writer.join();
            State::capture(&self.home, snapshot)?.write(&self.home.join(FILE))?;
            self.remove_copy()?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests;
