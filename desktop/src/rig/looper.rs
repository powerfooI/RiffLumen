use super::*;
use rifflumen::{
    practice::looper::{Action as Tape, Mode},
    session::{LoopControl, PracticeControl},
};

#[derive(Clone, Copy)]
pub enum LoopCommand {
    Panel,
    Tape(Tape),
    Toggle(LoopControl),
    Pattern(u8),
    Tempo(i8),
    Export,
}

impl LoopCommand {
    pub fn key(key: &str) -> Option<Self> {
        use LoopControl::*;
        Some(match key {
            "enter" => Self::Tape(Tape::Record),
            "p" => Self::Tape(Tape::Stop),
            "y" => Self::Tape(Tape::Undo),
            "w" => Self::Export,
            "f" => Self::Toggle(Wet),
            "i" => Self::Toggle(Quantize),
            "z" => Self::Toggle(Reverse),
            "o" => Self::Toggle(HalfSpeed),
            "d" => Self::Toggle(Drums),
            "left" => Self::Tempo(-1),
            "right" => Self::Tempo(1),
            _ => return None,
        })
    }
}

impl Rig {
    pub(super) fn loop_command(&mut self, cmd: LoopCommand) -> Result<()> {
        match cmd {
            LoopCommand::Panel => self.set_page(if self.page == Page::Looper {
                Page::Parameters
            } else {
                Page::Looper
            }),
            LoopCommand::Toggle(control) => self.session.toggle_loop_control(control)?,
            LoopCommand::Pattern(n) => self.session.set_drums(n),
            LoopCommand::Tempo(delta) => {
                self.session.adjust_practice(PracticeControl::Tempo, delta)
            }
            LoopCommand::Tape(action) => {
                let mode = self.session.loop_status().mode;
                if (action == Tape::Record && mode == Mode::Overdub)
                    || (action != Tape::Record && mode == Mode::Empty)
                {
                    return Ok(());
                }
                self.session.loop_action(action)?;
            }
            LoopCommand::Export => {
                self.session.export_loop(&self.home.join("takes"))?;
                self.message = self.language.loop_saved().into();
                if self.browser.category == Category::Recording {
                    self.rescan()?;
                }
            }
        }
        Ok(())
    }
}
