//! Monitor settings travel with a guitar. A library link follows edits to
//! a saved preset, while a private snapshot owns its own pedal settings.
use super::{absolute_assets, PreparedTone, Session};
use crate::library::{self, Entry};
use crate::preset::{factory, Preset, FACTORY};
use crate::Format;
use crate::{
    dsp::locks::{Lock, Locks},
    Diagnostic, Result,
};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

pub const MAX_INSTRUMENTS: usize = 32;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum InstrumentTone {
    #[default]
    Keep,
    Preset,
    Chain,
}

#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub struct Instrument {
    pub name: String,
    pub locks: Locks,
    #[serde(default)]
    pub tone: InstrumentTone,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preset: Option<Entry>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub chain: Option<Box<Preset>>,
}

/// This value can be built on a worker thread and applied on the UI thread.
pub struct PreparedInstrument {
    entry: Instrument,
    graph: Option<(PreparedTone, Option<Entry>)>,
}

fn valid_link(source: &Entry) -> bool {
    match source {
        Entry::Factory(n) => *n < FACTORY.len(),
        Entry::File(p) => {
            p.extension()
                .is_some_and(|s| s.eq_ignore_ascii_case("json"))
                && !p.components().any(|c| c == std::path::Component::ParentDir)
        }
    }
}

impl Instrument {
    fn available(&self, tone: InstrumentTone) -> bool {
        match tone {
            InstrumentTone::Keep => true,
            InstrumentTone::Preset => self.preset.is_some(),
            InstrumentTone::Chain => self.chain.is_some(),
        }
    }

    pub fn prepare(self, format: Format) -> Result<PreparedInstrument> {
        use InstrumentTone::*;
        let graph = match self.tone {
            Keep => None,
            Preset => {
                let entry = self
                    .preset
                    .clone()
                    .filter(valid_link)
                    .ok_or("Missing default preset")?;
                let board = match &entry {
                    Entry::Factory(i) => factory(*i),
                    Entry::File(path) => library::load(path)?,
                };
                Some((PreparedTone::new(board, format)?, Some(entry)))
            }
            Chain => {
                let board = self.chain.as_deref().ok_or("Missing instrument chain")?;
                Some((PreparedTone::new(board.clone(), format)?, None))
            }
        };
        Ok(PreparedInstrument { entry: self, graph })
    }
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
            preset: None,
            chain: None,
            tone: InstrumentTone::Keep,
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
    pub fn selected(&self) -> Option<usize> {
        self.selected
    }

    fn entry_mut(&mut self, i: usize) -> Result<&mut Instrument> {
        self.entries
            .get_mut(i)
            .ok_or_else(|| "Unknown instrument".into())
    }

    pub fn set_tone(&mut self, i: usize, tone: InstrumentTone) -> Result<()> {
        let entry = self.entry_mut(i)?;
        if !entry.available(tone) {
            return Err("Missing instrument tone".into());
        }
        entry.tone = tone;
        Ok(())
    }

    pub fn bind_preset(&mut self, i: usize, source: Option<Entry>) -> Result<()> {
        if source.as_ref().is_some_and(|s| !valid_link(s)) {
            return Err("Invalid default preset".into());
        }
        let entry = self.entry_mut(i)?;
        entry.preset = source;
        if entry.preset.is_some() {
            entry.tone = InstrumentTone::Preset;
        } else if entry.tone == InstrumentTone::Preset {
            entry.tone = InstrumentTone::Keep;
        }
        Ok(())
    }

    pub fn store_chain(&mut self, i: usize, session: &Session) -> Result<()> {
        let board = absolute_assets(session.board().clone())?;
        board.validate()?;
        // Bound the total contribution of snapshots to the session file.
        let others: Vec<_> = self
            .entries
            .iter()
            .enumerate()
            .filter(|(index, _)| *index != i)
            .filter_map(|(_, e)| e.chain.as_deref())
            .collect();
        if serde_json::to_vec(&(&others, &board))?.len() > 512 * 1024 {
            return Err("Instrument chain storage is full".into());
        }
        let entry = self.entry_mut(i)?;
        entry.chain = Some(Box::new(board));
        entry.tone = InstrumentTone::Chain;
        Ok(())
    }

    pub fn clear_chain(&mut self, i: usize) -> Result<()> {
        let entry = self.entry_mut(i)?;
        entry.chain = None;
        if entry.tone == InstrumentTone::Chain {
            entry.tone = InstrumentTone::Keep;
        }
        Ok(())
    }

    pub fn load(&mut self, session: &mut Session, i: usize) -> Result<()> {
        let entry = self.entries.get(i).ok_or("Unknown instrument")?;
        let prepared = entry.clone().prepare(session.format())?;
        self.load_prepared(session, i, prepared)
    }

    pub fn load_prepared(
        &mut self,
        session: &mut Session,
        i: usize,
        prepared: PreparedInstrument,
    ) -> Result<()> {
        if self.entries.get(i) != Some(&prepared.entry) {
            return Err("Instrument changed during preparation".into());
        }
        let locks = prepared.entry.locks;
        if let Some((tone, source)) = prepared.graph {
            session.recall_instrument(tone, source, locks)?;
        } else {
            session.set_locks(locks)?;
        }
        self.selected = Some(i);
        Ok(())
    }

    pub(super) fn files(&mut self, f: &mut impl FnMut(&Path) -> PathBuf) {
        for entry in &mut self.entries {
            if let Some(Entry::File(path)) = &mut entry.preset {
                *path = f(path);
            }
            if let Some(chain) = &mut entry.chain {
                for pedal in chain.lanes.iter_mut().flatten() {
                    if let Some(path) = &mut pedal.file {
                        *path = f(path);
                    }
                }
            }
        }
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
            if !entry.available(entry.tone) || entry.preset.as_ref().is_some_and(|s| !valid_link(s))
            {
                return Err(Diagnostic::InvalidSession.into());
            }
            if let Some(chain) = &entry.chain {
                chain.validate()?;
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
    fn legacy_profiles_remain_flat_and_unbound() -> Result<()> {
        let mut list: Instruments = serde_json::from_str(
            r#"{"entries":[{"name":"Old guitar","locks":[[-2,0,0],null,null,null]}],"selected":0}"#,
        )?;
        list.validate()?;
        let first = &list.entries()[0];
        assert_eq!(first.locks.compensation(), [0; 4]);
        assert_eq!(first.tone, InstrumentTone::Keep);
        assert!(first.preset.is_none() && first.chain.is_none());
        assert!(serde_json::to_value(first.locks)?.is_array());
        assert!(list.set_tone(0, InstrumentTone::Chain).is_err());
        assert!(list
            .bind_preset(0, Some(Entry::Factory(FACTORY.len())))
            .is_err());
        assert!(list
            .bind_preset(0, Some(Entry::File("../bad.json".into())))
            .is_err());
        list.entries[0].tone = InstrumentTone::Preset;
        assert!(list.validate().is_err());
        Ok(())
    }

    #[test]
    fn failed_or_stale_preparations_leave_the_playing_instrument_alone() -> Result<()> {
        let format = Format {
            rate: 48000,
            size: 128,
        };
        let mut s = Session::new(factory(0), format, 0, vec![], vec![]);
        let mut list = Instruments::default();
        list.save(&mut s, "A")?;
        list.store_chain(0, &s)?;
        let mut locks = s.locks();
        locks.set_compensation([3, -2, 0, 1])?;
        s.set_locks(locks)?;
        s.recall(factory(4))?;
        list.save(&mut s, "B")?;
        let history = s.history();
        let prepared = list.entries[0]
            .clone()
            .prepare(Format { size: 64, ..format })?;
        assert!(list.load_prepared(&mut s, 0, prepared).is_err());
        let stale = list.entries[0].clone().prepare(format)?;
        list.rename(0, "New A")?;
        assert!(list.load_prepared(&mut s, 0, stale).is_err());
        let mut chain = Preset::empty("Missing IR");
        chain.lanes[0].push(crate::preset::Pedal::asset(
            crate::preset::Kind::Ir,
            tempfile::tempdir()?.path().join("missing.wav"),
        ));
        list.entries[0].chain = Some(Box::new(chain));
        assert!(list.load(&mut s, 0).is_err());
        assert_eq!(s.board(), &factory(4));
        assert_eq!(s.locks(), locks);
        assert_eq!(list.active(&s), Some(1));
        assert_eq!(s.history(), history);
        Ok(())
    }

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
