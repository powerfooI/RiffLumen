//! Setlists contain snapshots of complete rigs. Recall publishes the selected rig
//! before returning a new cursor, so a failed prepare leaves selection intact.
use super::Session;
use crate::{preset::Preset, Diagnostic, Result};

pub const MAX_SONGS: usize = 24;

#[derive(Clone, Copy)]
pub enum Song {
    Current,
    Previous,
    Next,
}

/// Resolve relative asset names before saving a desktop snapshot.
pub fn absolute_assets(mut board: Preset) -> Result<Preset> {
    for pedal in board.lanes.iter_mut().flatten() {
        if let Some(file) = &mut pedal.file {
            *file = std::path::absolute(&*file)?;
        }
    }
    Ok(board)
}

impl Session {
    pub fn append_song(&self, list: &mut Vec<Preset>) -> Result<usize> {
        if list.len() >= MAX_SONGS {
            return Err(Diagnostic::SetlistFull.into());
        }
        let board = absolute_assets(self.board().clone())?;
        // Reserve half of session.json for the current edit, saved revision and preferences.
        if serde_json::to_vec_pretty(&(list.as_slice(), &board))?.len() > 1024 * 1024 {
            return Err(Diagnostic::SetlistFull.into());
        }
        list.push(board);
        Ok(list.len() - 1)
    }

    pub fn recall_song(&mut self, list: &[Preset], current: usize, song: Song) -> Result<usize> {
        if current >= list.len() {
            return Err("Invalid setlist index".into());
        }
        let index = match song {
            Song::Current => current,
            Song::Previous => current.checked_sub(1).unwrap_or(list.len() - 1),
            Song::Next => (current + 1) % list.len(),
        };
        self.recall(list[index].clone())?;
        Ok(index)
    }
}
