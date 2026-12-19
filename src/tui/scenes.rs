use super::{cycle, KeyCode, Page, Panel, Result, Settings};
use rifflumen::preset::SCENES;

impl Panel {
    pub(super) fn choose_scene(&mut self, i: usize) -> Result<()> {
        self.tools.scene = i;
        if self.session.board().scenes[i].is_none() {
            self.message = self.lang.scene_empty().into();
            return Ok(());
        }
        self.session.recall_scene(i)?;
        if self.tools.page == Page::Calibrate {
            self.tools.back();
        }
        Ok(())
    }

    pub(super) fn scene_key(&mut self, key: KeyCode, s: &Settings) -> Result<()> {
        let i = self.tools.scene;
        match key {
            KeyCode::Left
            | KeyCode::Right
            | KeyCode::Tab
            | KeyCode::BackTab
            | KeyCode::Up
            | KeyCode::Down => {
                self.tools.scene = cycle(
                    i,
                    SCENES,
                    matches!(key, KeyCode::Right | KeyCode::Tab | KeyCode::Down),
                );
            }
            KeyCode::Enter => self.choose_scene(i)?,
            KeyCode::Char('z' | 'Z' | 'u' | 'U' | '[' | ']') => {
                let mut next = self.session.board().clone();
                if next.scenes[i].is_none() {
                    return Err(self.lang.scene_empty().into());
                }
                match key {
                    KeyCode::Char('z' | 'Z') => {
                        if s.midi.is_none() {
                            return Err(self.lang.midi_disabled().into());
                        }
                        self.tools.midi.learn = Some(super::midi::Learn::Scene(i));
                        self.message = self.lang.midi_learn().into();
                        return Ok(());
                    }
                    KeyCode::Char('u' | 'U') => next.scene_cc[i] = None,
                    _ => {
                        let step = if key == KeyCode::Char(']') { 1 } else { -1 };
                        let start =
                            next.scene_cc[i].map_or(80 + i as i16, |cc| i16::from(cc) + step);
                        let cc = (0..120)
                            .map(|n| (start + n * step).rem_euclid(120) as u8)
                            .find(|&v| next.scene_cc_available(i, v))
                            .ok_or(self.lang.cc_conflict())?;
                        next.scene_cc[i] = Some(cc);
                        self.message = self.lang.bound_cc(cc);
                    }
                }
                self.apply(next)?;
            }
            KeyCode::Char('p' | 'P') => self.session.set_trails(!self.session.trails()),
            KeyCode::Char('d' | 'D' | 'w' | 'W') | KeyCode::Delete | KeyCode::Backspace => {
                let mut next = self.session.board().clone();
                match key {
                    KeyCode::Char('d' | 'D') => {
                        if next.scenes.iter().any(Option::is_some) {
                            return Err(self.lang.scene_keep().into());
                        }
                        next.seed_scenes()?;
                        self.tools.scene = 1;
                    }
                    KeyCode::Char('w' | 'W') => next.store_scene(i)?,
                    _ => next.clear_scene(i)?,
                }
                self.apply(next)?;
            }
            _ => {}
        }
        Ok(())
    }
}
