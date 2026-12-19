use super::{cycle, KeyCode, Page, Panel, Result, Settings};
use rifflumen::{
    editor::{Binding, Edit, SceneEdit},
    preset::SCENES,
};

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
            KeyCode::Char('z' | 'Z') => {
                if self.session.board().scenes[i].is_none() {
                    return Err(self.lang.scene_empty().into());
                }
                if s.midi.is_none() {
                    return Err(self.lang.midi_disabled().into());
                }
                self.tools.midi.learn = Some(Binding::Scene(i));
                self.message = self.lang.midi_learn().into();
            }
            KeyCode::Char('u' | 'U') => self.edit(Edit::Scene(SceneEdit::Unbind(i)))?,
            KeyCode::Char('[' | ']') => self.edit(Edit::Scene(SceneEdit::CycleBinding {
                scene: i,
                forward: key == KeyCode::Char(']'),
            }))?,
            KeyCode::Char('p' | 'P') => self.session.set_trails(!self.session.trails()),
            KeyCode::Char('d' | 'D') => {
                self.edit(Edit::Scene(SceneEdit::Seed))?;
                self.tools.scene = 1;
            }
            KeyCode::Char('w' | 'W') => self.edit(Edit::Scene(SceneEdit::Store(i)))?,
            KeyCode::Delete | KeyCode::Backspace => self.edit(Edit::Scene(SceneEdit::Clear(i)))?,
            _ => {}
        }
        Ok(())
    }
}
