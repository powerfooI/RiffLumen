use super::{cycle, KeyCode, Panel, Result};

use rifflumen::{
    editor::{Change, Edit, RouteControl},
    session::Song,
};

impl Panel {
    pub(super) fn route_key(&mut self, key: KeyCode) -> Result<()> {
        let i = self.tools.route_cursor;
        let control = RouteControl::ALL[i];
        let change = match key {
            KeyCode::Up | KeyCode::Down | KeyCode::Tab | KeyCode::BackTab => {
                self.tools.route_cursor = cycle(
                    i,
                    RouteControl::ALL.len(),
                    matches!(key, KeyCode::Down | KeyCode::Tab),
                );
                return Ok(());
            }
            KeyCode::Right | KeyCode::Char(']') => Change::Steps(1),
            KeyCode::Left | KeyCode::Char('[') => Change::Steps(-1),
            KeyCode::Char('}') => Change::Steps(10),
            KeyCode::Char('{') => Change::Steps(-10),
            KeyCode::Enter if matches!(control, RouteControl::Phase(_)) => Change::Steps(1),
            KeyCode::Delete => Change::Reset,
            _ => return Ok(()),
        };
        self.edit(Edit::Route(control, change))
    }

    pub(super) fn song_key(&mut self, key: KeyCode) -> Result<()> {
        let t = &mut self.tools;
        let list = &mut t.shelf.setlist;
        let n = list.len();
        let i = t.song;
        match key {
            KeyCode::Char('w' | 'W') => t.song = self.session.append_song(list)?,
            _ if n == 0 => {}
            KeyCode::Down | KeyCode::Up => t.song = cycle(i, n, key == KeyCode::Down),
            KeyCode::Left | KeyCode::Right => {
                let j = if key == KeyCode::Left {
                    i.saturating_sub(1)
                } else {
                    (i + 1).min(n - 1)
                };
                list.swap(i, j);
                t.song = j;
            }
            KeyCode::Delete | KeyCode::Backspace => {
                list.remove(i);
                t.song = i.min(list.len().saturating_sub(1));
            }
            KeyCode::Enter => self.recall_song(Song::Current)?,
            KeyCode::PageDown => self.recall_song(Song::Next)?,
            KeyCode::PageUp => self.recall_song(Song::Previous)?,
            _ => {}
        }
        Ok(())
    }

    pub(super) fn recall_song(&mut self, song: Song) -> Result<()> {
        let t = &mut self.tools;
        t.song = self.session.recall_song(&t.shelf.setlist, t.song, song)?;
        t.reset_cursor();
        Ok(())
    }
}
