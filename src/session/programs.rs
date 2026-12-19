//! Program numbering and save policy shared by interactive frontends.
use super::Session;
use crate::{
    library::{self, Category, Entry, PLUGIN_SLOTS},
    preset::{factory, Preset, FACTORY},
    Result,
};
use std::{
    fs,
    path::{Path, PathBuf},
};

pub struct Program {
    pub board: Preset,
    /// User plugin slots are not regular entries in the preset browser.
    pub entry: Option<Entry>,
}

impl Program {
    /// MIDI program changes use zero-based factory, slot, then sorted file indices.
    pub fn load(root: &Path, number: u8) -> Result<Option<Self>> {
        let n = usize::from(number);
        let (board, entry) = if n < FACTORY.len() {
            (factory(n), Some(Entry::Factory(n)))
        } else if n < FACTORY.len() + PLUGIN_SLOTS {
            (library::slot(root, n - FACTORY.len() + 1)?, None)
        } else {
            let files = library::scan(root, Category::Preset)?;
            let Some(path) = files.get(n - FACTORY.len() - PLUGIN_SLOTS) else {
                return Ok(None);
            };
            (library::load(path)?, Some(Entry::File(path.clone())))
        };
        Ok(Some(Self { board, entry }))
    }
}

pub enum SaveTarget {
    Preset,
    Slot(usize),
}

impl SaveTarget {
    pub fn allows_name_char(c: char) -> bool {
        c.is_alphanumeric() || matches!(c, ' ' | '_' | '-')
    }
}

pub enum SaveOutcome {
    NeedsConfirmation,
    Written(PathBuf),
}

impl Session {
    /// Only a successful named save advances the working preset's save point.
    pub fn save_as(
        &mut self,
        root: &Path,
        name: &str,
        target: SaveTarget,
        replace: bool,
    ) -> Result<SaveOutcome> {
        let mut next = self.board().clone();
        next.name = name.trim().to_owned();
        next.validate()?;
        let path = match target {
            SaveTarget::Preset => {
                if !next.name.chars().all(SaveTarget::allows_name_char) {
                    return Err("Invalid preset filename".into());
                }
                root.join("presets").join(format!("{}.json", next.name))
            }
            SaveTarget::Slot(n) if (1..=PLUGIN_SLOTS).contains(&n) => {
                root.join("plugin").join(format!("{n}.json"))
            }
            SaveTarget::Slot(_) => return Err("Invalid user slot".into()),
        };
        if !replace && path.try_exists()? {
            return Ok(SaveOutcome::NeedsConfirmation);
        }
        fs::create_dir_all(path.parent().unwrap())?;
        library::save(&next, &path, replace)?;
        if matches!(target, SaveTarget::Preset) {
            self.mark_saved(next.name);
        }
        Ok(SaveOutcome::Written(path))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Format;

    #[test]
    fn slots_and_unconfirmed_overwrites_never_move_the_save_point() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let mut session = Session::new(
            factory(0),
            Format {
                rate: 48000,
                size: 128,
            },
            0,
            vec![],
            vec![],
        );
        session
            .save_as(root, "One", SaveTarget::Preset, false)
            .unwrap();
        session.apply(factory(1)).unwrap();
        session
            .save_as(root, "Slot", SaveTarget::Slot(1), false)
            .unwrap();
        assert!(matches!(
            session
                .save_as(root, "One", SaveTarget::Preset, false)
                .unwrap(),
            SaveOutcome::NeedsConfirmation
        ));
        assert!(session
            .save_as(root, "../bad", SaveTarget::Preset, true)
            .is_err());
        assert!(session
            .save_as(root, "Invalid", SaveTarget::Slot(0), true)
            .is_err());
        assert!(session.dirty());
        assert_eq!(session.saved().name, "One");
        assert_eq!(session.board(), &factory(1));
        let slot = FACTORY.len() as u8;
        let file = slot + PLUGIN_SLOTS as u8;
        assert_eq!(Program::load(root, 0).unwrap().unwrap().board, factory(0));
        assert_eq!(
            Program::load(root, slot).unwrap().unwrap().board.name,
            "Slot"
        );
        assert_eq!(
            Program::load(root, file).unwrap().unwrap().board,
            *session.saved()
        );
        assert!(Program::load(root, file + 1).unwrap().is_none());
    }
}
