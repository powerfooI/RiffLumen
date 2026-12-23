//! An instrument is a named snapshot of monitor settings. It deliberately
//! carries neither device identifiers nor a copy of the playing preset.
use super::Session;
use crate::{
    dsp::locks::{Lock, Locks},
    Diagnostic, Result,
};
use serde::{Deserialize, Serialize};

pub const MAX_INSTRUMENTS: usize = 32;

#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub struct Instrument {
    pub name: String,
    pub locks: Locks,
}

#[derive(Default, Clone, PartialEq, Serialize, Deserialize)]
pub struct Instruments {
    entries: Vec<Instrument>,
    selected: Option<usize>,
}

impl Instruments {
    pub fn entries(&self) -> &[Instrument] {
        &self.entries
    }
    pub fn active(&self, session: &Session) -> Option<usize> {
        self.selected.filter(|&i| {
            self.entries
                .get(i)
                .is_some_and(|entry| entry.locks == session.locks())
        })
    }

    /// Input is always held, even when a player captures a preset's trim
    /// without first locking it. Other unlocked controls follow each preset.
    pub fn capture(session: &Session) -> Result<Locks> {
        let mut locks = session.locks();
        if locks.get(Lock::Input).is_none() {
            locks.set(Lock::Input, Some(Lock::Input.source(session.board())))?;
        }
        Ok(locks)
    }

    pub fn accepts(&self, name: &str, except: Option<usize>) -> bool {
        let key = name.to_lowercase();
        !name.is_empty()
            && name == name.trim()
            && name.chars().count() <= 48
            && !name.chars().any(char::is_control)
            && !self
                .entries
                .iter()
                .enumerate()
                .any(|(i, e)| Some(i) != except && e.name.to_lowercase() == key)
    }

    pub fn save(&mut self, session: &mut Session, name: &str) -> Result<()> {
        let name = name.trim();
        if !self.accepts(name, None) || self.entries.len() >= MAX_INSTRUMENTS {
            return Err("Invalid, duplicate or full instrument list".into());
        }
        let locks = Self::capture(session)?;
        session.set_locks(locks)?;
        self.selected = Some(self.entries.len());
        self.entries.push(Instrument {
            name: name.to_owned(),
            locks,
        });
        Ok(())
    }

    pub fn rename(&mut self, i: usize, name: &str) -> Result<()> {
        let name = name.trim();
        if !self.accepts(name, Some(i)) {
            return Err("Invalid or duplicate instrument name".into());
        }
        self.entries.get_mut(i).ok_or("Unknown instrument")?.name = name.to_owned();
        Ok(())
    }
    pub fn load(&mut self, session: &mut Session, i: usize) -> Result<()> {
        let entry = self.entries.get(i).ok_or("Unknown instrument")?;
        session.set_locks(entry.locks)?;
        self.selected = Some(i);
        Ok(())
    }
    pub fn update(&mut self, session: &mut Session, i: usize) -> Result<()> {
        let entry = self.entries.get_mut(i).ok_or("Unknown instrument")?;
        let locks = Self::capture(session)?;
        session.set_locks(locks)?;
        entry.locks = locks;
        self.selected = Some(i);
        Ok(())
    }
    pub fn remove(&mut self, i: usize) -> Result<()> {
        if i >= self.entries.len() {
            return Err("Unknown instrument".into());
        }
        self.entries.remove(i);
        self.selected = self
            .selected
            .filter(|&s| s != i)
            .map(|s| if s > i { s - 1 } else { s });
        Ok(())
    }

    pub(super) fn validate(&self) -> Result<()> {
        if self.entries.len() > MAX_INSTRUMENTS
            || self.selected.is_some_and(|i| i >= self.entries.len())
        {
            return Err(Diagnostic::InvalidSession.into());
        }
        for (i, entry) in self.entries.iter().enumerate() {
            if !self.accepts(&entry.name, Some(i)) || entry.locks.get(Lock::Input).is_none() {
                return Err(Diagnostic::InvalidSession.into());
            }
            entry.locks.validate()?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{preset::Preset, Format};

    #[test]
    fn invalid_profiles_cannot_replace_session_state() -> Result<()> {
        let mut s = Session::new(
            Preset::empty("A"),
            Format {
                rate: 48000,
                size: 128,
            },
            0,
            vec![],
            vec![],
        );
        let mut list = Instruments::default();
        for n in 0..MAX_INSTRUMENTS {
            list.save(&mut s, &format!("Bass {n}"))?;
        }
        assert!(list.save(&mut s, "One more").is_err());
        let before = list.clone();
        assert!(list.rename(0, "bass 1").is_err());
        assert!(list.rename(0, "x\ny").is_err());
        assert!(list.remove(99).is_err());
        assert!(list.load(&mut s, 99).is_err());
        assert!(list == before);
        list.validate()?;
        list.entries[0].locks = Locks::default();
        assert!(list.validate().is_err());
        list = before.clone();
        list.selected = Some(99);
        assert!(list.validate().is_err());
        list = before;
        list.entries[2].name = "Bass 1".into();
        assert!(list.validate().is_err());
        Ok(())
    }
}
