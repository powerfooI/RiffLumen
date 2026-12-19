//! Translate MIDI input according to the current page and learn target.
use super::{KeyCode, Page::*, Panel, Settings};
use rifflumen::{preset::Preset, session::Program, Result};

#[derive(Default)]
pub(super) struct Bindings {
    pub learn: Option<Learn>,
    switches: rifflumen::midi::Footswitches,
}
pub(super) enum Learn {
    Scene(usize),
    Parameter(usize),
    Switch,
}

impl Panel {
    pub(super) fn midi_events(
        &mut self,
        events: impl IntoIterator<Item = rifflumen::midi::Message>,
        s: &Settings,
    ) -> Result<()> {
        use rifflumen::midi::{control, Message};
        let mut next: Option<Preset> = None;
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
                    next = None;
                    self.session.sync();
                }
                Message::Control {
                    number: n @ 90..=92,
                    ..
                } if self.tools.page == Looper
                    && self.session.board().scene_cc_available(0, n)
                    && !self.session.board().scene_cc.contains(&Some(n)) =>
                {
                    if pressed {
                        self.loop_key(
                            [KeyCode::Enter, KeyCode::Char('p'), KeyCode::Char('y')]
                                [(n - 90) as usize],
                            s,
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
                        self.song_key(if n == 93 {
                            KeyCode::PageUp
                        } else {
                            KeyCode::PageDown
                        })?;
                        next = None;
                        self.session.sync();
                    }
                }
                Message::Control { number, value } => {
                    let learn = self.tools.midi.learn.take();
                    let board = next.as_ref().unwrap_or_else(|| self.session.board());
                    if let Some(Learn::Scene(i)) = learn {
                        if !board.scene_cc_available(i, number) {
                            return Err(self.lang.cc_conflict().into());
                        }
                        let mut mapped = board.clone();
                        mapped.scene_cc[i] = Some(number);
                        next = Some(mapped);
                        self.message = self.lang.bound_cc(number);
                        continue;
                    }
                    if let Some(i) = board.scene_cc.iter().position(|&n| n == Some(number)) {
                        if learn.is_some() {
                            return Err(self.lang.cc_conflict().into());
                        }
                        if pressed {
                            if let Some(board) = next.take() {
                                self.apply(board)?;
                            }
                            self.choose_scene(i)?;
                        }
                        continue;
                    }
                    let board = next.get_or_insert_with(|| self.session.board().clone());
                    let t = &self.tools;
                    if let Some(slot) = learn {
                        if t.page == Chain && t.row > 0 {
                            let fx = &mut board.lanes[t.lane][t.row - 1];
                            match slot {
                                Learn::Switch => fx.midi[3] = Some(number),
                                Learn::Parameter(i) => fx.bind(i, number),
                                Learn::Scene(_) => unreachable!(),
                            }
                            self.message = self.lang.bound_cc(number);
                        }
                    }
                    control(board, number, value);
                }
            }
        }
        if let Some(board) = next {
            if board != *self.session.board() {
                self.apply(board)?;
            }
        }
        Ok(())
    }
}
