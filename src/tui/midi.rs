//! Translate MIDI input according to the current page and learn target.
use super::{Page::*, Panel, Settings};
use rifflumen::{
    editor::{Binding, Edit, Feedback},
    midi::Message,
    practice::looper::Action,
    session::{Program, Song},
    Result,
};

#[derive(Default)]
pub(super) struct Bindings {
    pub learn: Option<Binding>,
    switches: rifflumen::midi::Footswitches,
}
impl Panel {
    pub(super) fn midi_events(
        &mut self,
        events: impl IntoIterator<Item = Message>,
        s: &Settings,
    ) -> Result<()> {
        let mut pending = Vec::new();
        for event in events {
            let pressed = if let Message::Control { number, value } = event {
                self.tools.midi.switches.press(number, value)
            } else {
                false
            };
            if self.tools.page == Save {
                continue;
            }
            match event {
                Message::Program(pc) => {
                    self.tools.midi.learn = None;
                    let Some(program) = Program::load(&s.home, pc)? else {
                        continue;
                    };
                    self.recall(program.board)?;
                    if let Some(entry) = program.entry {
                        self.tools.visit(entry);
                    }
                    pending.clear();
                }
                Message::Control {
                    number: n @ 90..=92,
                    ..
                } if self.tools.page == Looper
                    && self.session.board().scene_cc_available(0, n)
                    && !self.session.board().scene_cc.contains(&Some(n)) =>
                {
                    if pressed {
                        self.session.loop_action(
                            [Action::Record, Action::Stop, Action::Undo][usize::from(n - 90)],
                        )?;
                    }
                }
                Message::Control {
                    number: n @ 93..=94,
                    ..
                } if self.tools.page == Setlist
                    && self.session.board().scene_cc_available(0, n)
                    && !self.session.board().scene_cc.contains(&Some(n)) =>
                {
                    if pressed && !self.tools.shelf.setlist.is_empty() {
                        self.recall_song(if n == 93 { Song::Previous } else { Song::Next })?;
                        pending.clear();
                    }
                }
                Message::Control { number, value } => {
                    if let Some(target) = self.tools.midi.learn.take() {
                        let bind = Edit::Bind { target, number };
                        if matches!(target, Binding::Scene(_)) {
                            // The next message may already address this new scene switch.
                            self.edit(bind)?;
                            continue;
                        }
                        pending.push(bind);
                    } else if let Some(i) = self
                        .session
                        .board()
                        .scene_cc
                        .iter()
                        .position(|&n| n == Some(number))
                    {
                        if pressed {
                            self.flush_controls(&mut pending)?;
                            self.choose_scene(i)?;
                        }
                        continue;
                    }
                    pending.push(Edit::Control { number, value });
                }
            }
        }
        self.flush_controls(&mut pending)
    }

    fn flush_controls(&mut self, pending: &mut Vec<Edit>) -> Result<()> {
        if !pending.is_empty() {
            let feedback = self.session.edit_many(pending.drain(..))?;
            // Unmapped messages and repeated CC values must not dismiss calibration.
            if feedback != Feedback::Unchanged {
                self.after_edit(feedback);
            }
        }
        Ok(())
    }
}
