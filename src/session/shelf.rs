//! Per-library collections. Selection, sorting the browser and search queries
//! belong to the frontend and never change the saved collections.
use super::{Session, MAX_SONGS};
use crate::{library::Entry, preset::Preset, Diagnostic, Result};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

const MAX_RECENT: usize = 20;

#[derive(Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Shelf {
    #[serde(default)]
    pub instruments: super::Instruments,
    favorites: Vec<Entry>,
    #[serde(default)]
    setlist: Vec<Preset>,
    recent: Vec<Entry>,
}

impl Shelf {
    pub fn favorites(&self) -> &[Entry] {
        &self.favorites
    }

    pub fn recent(&self) -> &[Entry] {
        &self.recent
    }

    pub fn visit(&mut self, entry: Entry) {
        self.recent.retain(|e| e != &entry);
        self.recent.insert(0, entry);
        self.recent.truncate(MAX_RECENT);
    }

    pub fn toggle_favorite(&mut self, entry: Entry) {
        if let Some(i) = self.favorites.iter().position(|e| e == &entry) {
            self.favorites.remove(i);
        } else {
            self.favorites.push(entry);
        }
    }

    pub fn setlist(&self) -> &[Preset] {
        &self.setlist
    }

    pub fn append_song(&mut self, session: &Session) -> Result<usize> {
        session.append_song(&mut self.setlist)
    }

    /// Move a rig and return its new index. Reject stale indices before mutating.
    pub fn move_song(&mut self, from: usize, to: usize) -> Result<usize> {
        if from >= self.setlist.len() || to >= self.setlist.len() {
            return Err("Invalid setlist index".into());
        }
        if from != to {
            let song = self.setlist.remove(from);
            self.setlist.insert(to, song);
        }
        Ok(to)
    }

    /// Return the next selection, or zero when the last rig was removed.
    pub fn remove_song(&mut self, index: usize) -> Result<usize> {
        if index >= self.setlist.len() {
            return Err("Invalid setlist index".into());
        }
        self.setlist.remove(index);
        Ok(index.min(self.setlist.len().saturating_sub(1)))
    }

    pub(crate) fn validate(&self) -> Result<()> {
        self.instruments.validate()?;
        if self.setlist.len() > MAX_SONGS || self.recent.len() > MAX_RECENT {
            return Err(Diagnostic::InvalidSession.into());
        }
        for board in &self.setlist {
            board.validate()?;
        }
        Ok(())
    }

    pub(crate) fn files(&mut self, mut f: impl FnMut(&Path) -> PathBuf) {
        for entry in self.favorites.iter_mut().chain(&mut self.recent) {
            if let Entry::File(path) = entry {
                *path = f(path);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{preset::factory, Format};

    #[test]
    fn collection_order_and_recency_are_independent() {
        let mut shelf = Shelf::default();
        let favorite = Entry::Factory(2);
        shelf.toggle_favorite(favorite.clone());
        for n in 0..=MAX_RECENT {
            shelf.visit(Entry::File(format!("{n}.json").into()));
        }
        let oldest = Entry::File("1.json".into());
        shelf.visit(oldest.clone());
        assert_eq!(shelf.favorites(), std::slice::from_ref(&favorite));
        assert_eq!(shelf.recent().len(), MAX_RECENT);
        assert_eq!(shelf.recent()[0], oldest);
        assert!(!shelf.recent()[1..].contains(&oldest));
        shelf.toggle_favorite(favorite);
        assert!(shelf.favorites().is_empty());
    }

    #[test]
    fn setlist_edits_are_checked_and_keep_snapshots() -> Result<()> {
        let mut s = Session::new(
            factory(0),
            Format {
                rate: 48000,
                size: 128,
            },
            0,
            vec![],
            vec![],
        );
        let mut shelf = Shelf::default();
        for n in 0..3 {
            s.recall(factory(n))?;
            assert_eq!(shelf.append_song(&s)?, n);
        }
        assert_eq!(shelf.move_song(0, 2)?, 2);
        assert!(shelf.move_song(3, 1).is_err());
        assert!(shelf.move_song(0, 3).is_err());
        assert!(shelf.remove_song(3).is_err());
        assert_eq!(shelf.setlist(), [factory(1), factory(2), factory(0)]);
        assert_eq!(shelf.remove_song(2)?, 1);
        assert_eq!(shelf.remove_song(0)?, 0);
        assert_eq!(shelf.remove_song(0)?, 0);
        assert!(shelf.setlist().is_empty());
        Ok(())
    }
}
