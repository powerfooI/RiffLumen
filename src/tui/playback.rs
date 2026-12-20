//! Map terminal gestures to session playback and recording commands.
use super::{cycle, KeyCode, Page::*, Panel, Settings};
use crate::terminal_text::TerminalText;
use rifflumen::{
    session::{Playback, PracticeControl},
    Result,
};
use std::path::PathBuf;

impl Panel {
    pub(super) fn record(&mut self, s: &Settings) -> Result<()> {
        if let Some(seconds) = self.session.toggle_recording(&s.home.join("takes"))? {
            self.message = self.lang.saved_take(seconds);
            if self.tools.page == Library {
                self.tools.refresh(s)?;
            }
        }
        Ok(())
    }
    pub(super) fn load_track(&mut self, path: PathBuf, reamp: bool) -> Result<()> {
        self.session.load_track(path, reamp)?;
        if self.tools.page != Compare {
            self.tools.page = Jam;
        }
        Ok(())
    }

    pub(super) fn jam_key(&mut self, k: KeyCode) -> Result<()> {
        use PracticeControl::*;
        const CONTROLS: [PracticeControl; 6] = [Tempo, Beats, Click, Track, Speed, Pitch];
        let session = &mut self.session;
        match k {
            KeyCode::Up | KeyCode::Down | KeyCode::Tab | KeyCode::BackTab => {
                self.tools.jam = cycle(
                    self.tools.jam,
                    CONTROLS.len(),
                    matches!(k, KeyCode::Down | KeyCode::Tab),
                )
            }
            KeyCode::Right | KeyCode::Left => {
                let step = if k == KeyCode::Right { 1 } else { -1 };
                session.adjust_practice(CONTROLS[self.tools.jam], step);
            }
            KeyCode::Char('h' | 'H') => session.tap_tempo(std::time::Instant::now()),
            KeyCode::Char('k' | 'K') => session.toggle_metronome(),
            KeyCode::Char('o' | 'O') => session.toggle_repeat(),
            KeyCode::Char('y' | 'Y') => session.reamp_last_take()?,
            KeyCode::Enter => session.playback(Playback::Toggle)?,
            KeyCode::Char('a' | 'A') => session.playback(Playback::MarkStart)?,
            KeyCode::Char('b' | 'B') => session.playback(Playback::MarkEnd)?,
            KeyCode::Char('c' | 'C') => session.playback(Playback::ClearRegion)?,
            KeyCode::Char('[') => session.playback(Playback::SeekBy(-5.))?,
            KeyCode::Char(']') => session.playback(Playback::SeekBy(5.))?,
            _ => {}
        }
        Ok(())
    }
}
