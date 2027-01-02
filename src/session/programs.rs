//! Program numbering and save policy shared by interactive frontends.
use super::{Session, Shelf};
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
            let mut files = library::scan(root, Category::Preset)?;
            let packs = library::packs_dir(root);
            files.retain(|file| !file.starts_with(&packs));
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

    fn valid_filename(name: &str) -> bool {
        if name.is_empty() || !name.chars().all(Self::allows_name_char) {
            return false;
        }
        // Windows still interprets these as devices with a .json extension.
        #[cfg(windows)]
        {
            let upper = name.to_ascii_uppercase();
            if matches!(upper.as_str(), "CON" | "PRN" | "AUX" | "NUL")
                || upper
                    .strip_prefix("COM")
                    .or_else(|| upper.strip_prefix("LPT"))
                    .is_some_and(|n| n.chars().count() == 1 && "123456789¹²³".contains(n))
            {
                return false;
            }
        }
        true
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
                if !SaveTarget::valid_filename(&next.name) {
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
            self.mark_saved(next.name, Entry::File(path.clone()));
        }
        Ok(SaveOutcome::Written(path))
    }
    /// Only a regular preset belonging to this library can be changed in place.
    /// Never replace an external file or a file changed since it was opened.
    fn local_source(&self, root: &Path) -> Result<PathBuf> {
        let Some(Entry::File(path)) = self.source() else {
            return Err("Select a local preset".into());
        };
        if path.starts_with(library::packs_dir(root))
            || !library::scan(root, Category::Preset)?.contains(path)
            || library::load(path)? != *self.saved()
        {
            return Err(crate::Diagnostic::PresetChanged.into());
        }
        Ok(path.clone())
    }

    pub fn overwrite_preset(&mut self, root: &Path) -> Result<PathBuf> {
        let path = self.local_source(root)?;
        library::save(self.board(), &path, true)?;
        self.mark_saved(self.board().name.clone(), Entry::File(path.clone()));
        Ok(path)
    }

    /// Rename the saved version in the same folder. Working edits remain unsaved.
    pub fn rename_preset(&mut self, root: &Path, name: &str, shelf: &mut Shelf) -> Result<PathBuf> {
        let name = name.trim();
        if !SaveTarget::valid_filename(name) {
            return Err("Invalid preset filename".into());
        }
        let path = self.local_source(root)?;
        let target = path.with_file_name(format!("{name}.json"));
        let mut saved = self.saved().clone();
        saved.name = name.to_owned();
        saved.validate()?;
        if target != path {
            if target.try_exists()? {
                return Err(crate::Diagnostic::PresetNameTaken.into());
            }
            library::save(&saved, &target, false)?;
            // Commit the new file before retiring the old one. On failure leave
            // both copies on disk so an external modification cannot be lost.
            if library::load(&path)? != *self.saved() {
                return Err("Preset changed during rename".into());
            }
            fs::remove_file(&path)?;
        } else if saved != *self.saved() {
            library::save(&saved, &path, true)?;
        }
        self.finish_parameter_edit();
        let old = Entry::File(path.clone());
        let source = Entry::File(target.clone());
        let point = std::sync::Arc::new(super::SavePoint {
            board: saved,
            source: Some(source.clone()),
        });
        for timeline in std::iter::once(&mut self.edits).chain(self.alternate.iter_mut()) {
            for revision in std::iter::once(&mut timeline.now)
                .chain(timeline.past.iter_mut())
                .chain(&mut timeline.future)
            {
                if revision.saved.source.as_ref() == Some(&old) {
                    revision.board.name = name.to_owned();
                    revision.saved = point.clone();
                }
            }
        }
        if let Some(monitor) = &mut self.monitor {
            monitor.controller.rename(name);
        }
        shelf.files(|p| {
            if p == path {
                target.clone()
            } else {
                p.to_owned()
            }
        });
        Ok(target)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Format;

    #[cfg(windows)]
    #[test]
    fn preset_names_must_not_address_windows_devices() {
        for name in ["con", "PRN", "AuX", "NUL", "com1", "LPT9", "com¹"] {
            assert!(!SaveTarget::valid_filename(name));
        }
        for name in ["Console", "COM10", "LPT", "吉他 01"] {
            assert!(SaveTarget::valid_filename(name));
        }
    }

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
