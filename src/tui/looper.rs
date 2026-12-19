use super::{KeyCode, Panel, Settings};
use rifflumen::{
    practice::looper::Action,
    session::{LoopControl, PracticeControl},
    Result,
};

impl Panel {
    pub(super) fn loop_key(&mut self, key: KeyCode, s: &Settings) -> Result<()> {
        let session = &mut self.session;
        match key {
            KeyCode::Char('f' | 'F') => session.toggle_loop_control(LoopControl::Wet)?,
            KeyCode::Char('i' | 'I') => session.toggle_loop_control(LoopControl::Quantize)?,
            KeyCode::Char('z' | 'Z') => session.toggle_loop_control(LoopControl::Reverse)?,
            KeyCode::Char('o' | 'O') => session.toggle_loop_control(LoopControl::HalfSpeed)?,
            KeyCode::Char('d' | 'D') => session.toggle_loop_control(LoopControl::Drums)?,
            KeyCode::Char('k' | 'K') => session.toggle_metronome(),
            KeyCode::Left => session.adjust_practice(PracticeControl::Tempo, -1),
            KeyCode::Right => session.adjust_practice(PracticeControl::Tempo, 1),
            KeyCode::Char('w' | 'W') => {
                session.export_loop(&s.home.join("takes"))?;
                self.message = self.lang.loop_saved().into();
            }
            KeyCode::Enter => session.loop_action(Action::Record)?,
            KeyCode::Char('p' | 'P') => session.loop_action(Action::Stop)?,
            KeyCode::Char('y' | 'Y') => session.loop_action(Action::Undo)?,
            KeyCode::Delete => session.loop_action(Action::Clear)?,
            _ => {}
        }
        Ok(())
    }
}
