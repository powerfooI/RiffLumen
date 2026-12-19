//! Map terminal gestures to session playback and recording commands.
use super::{cycle, KeyCode, Page::*, Panel, Settings};
use rifflumen::Result;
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
        self.session.transport.load(path, reamp)?;
        if self.tools.page != Compare {
            self.tools.page = Jam;
        }
        Ok(())
    }

    pub(super) fn poll_track(&mut self) -> Result<()> {
        if self.session.poll_track()? {
            self.tools.compare.reset_source();
        }
        Ok(())
    }

    pub(super) fn jam_key(&mut self, k: KeyCode) -> Result<()> {
        let t = &mut self.session.transport;
        match k {
            KeyCode::Up | KeyCode::Down | KeyCode::Tab | KeyCode::BackTab => {
                self.tools.jam = cycle(self.tools.jam, 6, matches!(k, KeyCode::Down | KeyCode::Tab))
            }
            KeyCode::Right | KeyCode::Left => {
                let d = if k == KeyCode::Right { 1_i16 } else { -1 };
                match self.tools.jam {
                    0 => t.mix.bpm = (t.mix.bpm as i16 + d).clamp(30, 300) as u16,
                    1 => t.mix.beats = (t.mix.beats as i16 + d).clamp(1, 16) as u8,
                    2 => t.mix.click = (t.mix.click as i16 + d * 5).clamp(0, 100) as u8,
                    3 => t.mix.track = (t.mix.track as i16 + d * 5).clamp(0, 100) as u8,
                    4 => t.mix.speed = (t.mix.speed as i16 + d * 5).clamp(25, 200) as u8,
                    _ => t.semitones = (t.semitones + d as i8).clamp(-12, 12),
                }
            }
            KeyCode::Char('h' | 'H') => t.tap(std::time::Instant::now()),
            KeyCode::Char('k' | 'K') => t.mix.click = if t.mix.click == 0 { 40 } else { 0 },
            KeyCode::Char('o' | 'O') => t.mix.repeat = !t.mix.repeat,
            KeyCode::Char('y' | 'Y') => {
                let take = t.last_take.clone().ok_or(self.lang.record_first())?;
                if self
                    .session
                    .monitor
                    .as_ref()
                    .is_some_and(|m| m.practice.recorder.running())
                {
                    return Err(self.lang.finish_take().into());
                }
                self.load_track(take, true)?;
            }
            KeyCode::Enter | KeyCode::Char('a' | 'A' | 'b' | 'B' | 'c' | 'C' | '[' | ']') => {
                let player = &self
                    .session
                    .monitor
                    .as_ref()
                    .ok_or(self.lang.monitor_first())?
                    .practice;
                if t.audio().is_none() {
                    return Err(self.lang.choose_track().into());
                }
                let now = player.position();
                match k {
                    KeyCode::Enter => player.play(!player.playing()),
                    KeyCode::Char('a' | 'A') => {
                        t.region_start = now;
                        t.region_end = 0.;
                    }
                    KeyCode::Char('b' | 'B') if now > t.region_start => {
                        t.region_end = now;
                        t.mix.repeat = true;
                    }
                    KeyCode::Char('c' | 'C') => {
                        t.region_start = 0.;
                        t.region_end = 0.;
                        t.mix.repeat = false;
                    }
                    KeyCode::Char('[') => player.seek(now - 5.),
                    KeyCode::Char(']') => player.seek((now + 5.).min(t.duration())),
                    _ => {}
                }
                player.region(t.region_start, t.region_end);
            }
            _ => {}
        }
        Ok(())
    }
}
