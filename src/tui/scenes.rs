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

    pub(super) fn scene_key(&mut self, key: KeyCode, _s: &Settings) -> Result<()> {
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
            KeyCode::Char('p' | 'P') => self.session.trails = !self.session.trails,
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
