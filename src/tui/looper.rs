use super::{KeyCode, Panel, Settings};
use rifflumen::{
    practice::looper::{Action, Mode},
    Result,
};

impl Panel {
    pub(super) fn loop_key(&mut self, key: KeyCode, s: &Settings) -> Result<()> {
        let t = &mut self.session.transport;
        let state = self
            .session
            .monitor
            .as_ref()
            .map(|m| m.practice.looper.status())
            .unwrap_or_default();
        match key {
            KeyCode::Char('f' | 'F') => {
                if state.mode != Mode::Empty {
                    return Err(self.lang.loop_delete().into());
                }
                t.loop_options.wet = !t.loop_options.wet;
            }
            KeyCode::Char('i' | 'I') => t.loop_options.quantize = !t.loop_options.quantize,
            KeyCode::Char('z' | 'Z') => t.loop_options.reverse = !t.loop_options.reverse,
            KeyCode::Char('o' | 'O') => t.loop_options.half = !t.loop_options.half,
            KeyCode::Char('d' | 'D') => t.drums = (t.drums + 1) % 4,
            KeyCode::Char('k' | 'K') => t.mix.click = if t.mix.click == 0 { 25 } else { 0 },
            KeyCode::Left => t.mix.bpm = (t.mix.bpm - 1).max(30),
            KeyCode::Right => t.mix.bpm = (t.mix.bpm + 1).min(300),
            KeyCode::Char('w' | 'W') => {
                if state.mode != Mode::Stopped {
                    return Err(self.lang.loop_save().into());
                }
                let folder = s.home.join("takes");
                std::fs::create_dir_all(&folder)?;
                let now = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)?
                    .as_millis();
                let l = &mut self
                    .session
                    .monitor
                    .as_mut()
                    .ok_or(self.lang.monitor_record())?
                    .practice
                    .looper;
                l.export(&folder.join(format!(
                    "{now}-loop-{}.wav",
                    if state.wet { "wet" } else { "dry" }
                )))?;
                self.message = self.lang.loop_saved().into();
            }
            _ => {
                let action = match key {
                    KeyCode::Enter
                        if state.mode == Mode::Playing
                            && (t.loop_options.half || t.loop_options.reverse) =>
                    {
                        return Err(self.lang.loop_normal().into())
                    }
                    KeyCode::Enter => Action::Record,
                    KeyCode::Char('p' | 'P') => Action::Stop,
                    KeyCode::Char('y' | 'Y') => Action::Undo,
                    KeyCode::Delete => Action::Clear,
                    _ => return Ok(()),
                };
                let l = &mut self
                    .session
                    .monitor
                    .as_mut()
                    .ok_or(self.lang.monitor_record())?
                    .practice
                    .looper;
                l.configure(t.loop_options);
                l.request(action)?;
            }
        }
        Ok(())
    }
}
