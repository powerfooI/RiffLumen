use super::{cycle, KeyCode, Panel, Result};

use rifflumen::session::Song;
pub(super) const ROUTE_ROWS: usize = 11;

impl Panel {
    pub(super) fn route_key(&mut self, key: KeyCode) -> Result<()> {
        let i = self.tools.route_cursor;
        let step: i16 = match key {
            KeyCode::Up | KeyCode::Down | KeyCode::Tab | KeyCode::BackTab => {
                self.tools.route_cursor =
                    cycle(i, ROUTE_ROWS, matches!(key, KeyCode::Down | KeyCode::Tab));
                return Ok(());
            }
            KeyCode::Right | KeyCode::Char(']') => 1,
            KeyCode::Left | KeyCode::Char('[') => -1,
            KeyCode::Char('}') => 10,
            KeyCode::Char('{') => -10,
            KeyCode::Enter if matches!(i, 6 | 10) => 1,
            KeyCode::Delete => 0,
            _ => return Ok(()),
        };
        let mut next = self.session.board().clone();
        let shared = next.shared_slots();
        let r = &mut next.routing;
        let edit = |x: i16, min, max, reset| {
            if step == 0 {
                reset
            } else {
                (x + step).clamp(min, max)
            }
        };
        match i {
            0 => r.prefix = edit(shared as i16, 0, next.lanes[0].len() as i16, 0) as u8,
            1 => {
                let hz = r.hz as i16;
                r.hz = if step == 0 || (step < 0 && hz <= 40) {
                    0
                } else if hz == 0 {
                    800
                } else {
                    (hz + step * if hz <= 200 { 10 } else { 50 }).clamp(40, 12000) as u16
                };
            }
            2 => next.blend = edit(next.blend as i16, 0, 100, 50) as u8,
            _ => {
                let branch = &mut r.branches[(i - 3) / 4];
                match (i - 3) % 4 {
                    0 => branch.db = edit(branch.db, -24, 12, 0),
                    1 => branch.pan = edit(branch.pan, -100, 100, 0),
                    2 => branch.delay = edit(branch.delay as i16, 0, 2048, 0) as u16,
                    _ => branch.invert = step != 0 && !branch.invert,
                }
            }
        }
        self.apply(next)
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
