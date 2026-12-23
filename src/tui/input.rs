//! Keyboard and pointer dispatch. Modal input takes precedence over shortcuts.
use super::*;
use crate::terminal_text::TerminalText;
use rifflumen::editor::{Change, Global};

impl Panel {
    pub(super) fn input(&mut self, e: Event, s: &Settings) -> Option<Result<bool>> {
        if let Event::Mouse(m) = e {
            if m.kind == MouseEventKind::Moved {
                return None;
            }
            if self.tools.page == Page::Chain && !self.deck.help {
                if matches!(m.kind, MouseEventKind::Down(_)) {
                    self.tools.midi.learn = None;
                    self.message.clear();
                }
                if let Some(result) = self.chain_mouse(m, s) {
                    return Some(result.map(|()| false));
                }
                if self.tools.chain.drag.is_some() {
                    return None;
                }
            }
        }
        let key = self.event(e)?;
        if self.tools.chain.drag.take().is_some() && key.code == KeyCode::Esc {
            return Some(Ok(false));
        }
        Some(self.dispatch(key, s))
    }

    pub(super) fn event(&mut self, e: Event) -> Option<KeyEvent> {
        let t = &mut self.tools;
        match e {
            Event::Key(k) if k.kind != KeyEventKind::Release => Some(k),
            Event::Mouse(m) => {
                let (area, action) = self
                    .deck
                    .hits
                    .iter()
                    .rev()
                    .find(|(rect, _)| rect.contains((m.column, m.row).into()))?;
                match (*action, m.kind) {
                    (Hit::Timeline, MouseEventKind::Down(MouseButton::Left)) => {
                        let progress = f32::from(m.column - area.x) / f32::from(area.width);
                        self.session
                            .cue(progress * self.session.transport().duration())
                            .ok()?;
                        Some(KeyCode::Null.into())
                    }
                    // B on the keyboard marks a region in Practice. The header
                    // badge still controls global bypass.
                    (Hit::Key(KeyCode::Char('b')), MouseEventKind::Down(MouseButton::Left))
                        if t.page == Page::Jam =>
                    {
                        self.session.set_bypassed(false);
                        Some(KeyCode::Null.into())
                    }
                    (Hit::Key(code), MouseEventKind::Down(MouseButton::Left)) => Some(code.into()),
                    (Hit::Lane(i), MouseEventKind::Down(MouseButton::Left)) => {
                        t.select(i, 0);
                        Some(KeyCode::Null.into())
                    }
                    (Hit::Collection(i), MouseEventKind::Down(MouseButton::Left)) => {
                        t.collection = i;
                        t.index = 0;
                        t.refilter();
                        Some(KeyCode::Null.into())
                    }
                    (Hit::Favorite(i), MouseEventKind::Down(MouseButton::Left)) => {
                        t.index = i;
                        Some(KeyCode::Char('*').into())
                    }
                    (Hit::Category(i), MouseEventKind::Down(MouseButton::Left)) => {
                        t.change_category(i);
                        Some(KeyCode::Char('u').into())
                    }
                    (Hit::Parameter(i), kind) => {
                        let key = match kind {
                            MouseEventKind::ScrollUp => KeyCode::Right,
                            MouseEventKind::ScrollDown => KeyCode::Left,
                            MouseEventKind::Down(MouseButton::Left) => KeyCode::Null,
                            _ => return None,
                        };
                        t.param = i;
                        Some(key.into())
                    }
                    (Hit::Row(i), MouseEventKind::Down(MouseButton::Left)) => {
                        let activate = match t.page {
                            Page::Routing => {
                                t.route_cursor = i;
                                false
                            }
                            Page::Setlist => {
                                t.song = i;
                                true
                            }
                            Page::Library | Page::Add => {
                                t.index = i;
                                true
                            }
                            Page::Jam => {
                                t.jam = i;
                                false
                            }
                            _ => return None,
                        };
                        Some(
                            if activate {
                                KeyCode::Enter
                            } else {
                                KeyCode::Null
                            }
                            .into(),
                        )
                    }
                    (Hit::Row(_), MouseEventKind::ScrollUp) => Some(KeyCode::Up.into()),
                    (Hit::Row(_), MouseEventKind::ScrollDown) => Some(KeyCode::Down.into()),
                    (hit @ (Hit::Knob(i) | Hit::Switch(i)), kind) => {
                        let code = match kind {
                            MouseEventKind::Down(MouseButton::Left)
                                if matches!(hit, Hit::Switch(_)) =>
                            {
                                KeyCode::Enter
                            }
                            MouseEventKind::Down(MouseButton::Left) => KeyCode::Null,
                            MouseEventKind::ScrollUp => KeyCode::Char(']'),
                            MouseEventKind::ScrollDown => KeyCode::Char('['),
                            _ => return None,
                        };
                        self.deck.knob = i;
                        Some(code.into())
                    }
                    _ => None,
                }
            }
            _ => None,
        }
    }

    pub(super) fn dispatch(&mut self, k: KeyEvent, settings: &Settings) -> Result<bool> {
        // Handle the language key before modal text input and MIDI learn.
        if k.code == KeyCode::F(6) {
            if k.kind == KeyEventKind::Press {
                self.lang.toggle();
                self.message.clear();
                if self.tools.midi.learn.is_some() {
                    self.message.push_str(self.lang.midi_learn());
                }
            }
            return Ok(false);
        }
        self.tools.midi.learn = None;
        self.message.clear();
        if k.code == KeyCode::Char('c') && k.modifiers.contains(KeyModifiers::CONTROL) {
            return Ok(true);
        }
        if !self.deck.help && self.tools.typing() && k.code != KeyCode::F(1) {
            if k.modifiers.contains(KeyModifiers::CONTROL) {
                return Ok(false);
            }
            if self.tools.page == Page::Save {
                // Holding Enter must not confirm an overwrite on key repeat.
                if k.code != KeyCode::Enter || k.kind == KeyEventKind::Press {
                    self.save_key(k.code, settings)?;
                }
                return Ok(false);
            }
            if self.tools.filter_key(k.code) {
                return Ok(false);
            }
        }
        match k.code {
            KeyCode::Esc if self.deck.help => self.deck.help = false,
            KeyCode::Char('?') | KeyCode::F(1) => self.deck.help = !self.deck.help,
            KeyCode::Char('m' | 'M') => self.session.change(3, None)?,
            _ if self.deck.help => {}
            KeyCode::Char(c @ ('z' | 'y')) if k.modifiers.contains(KeyModifiers::CONTROL) => {
                if c == 'z' {
                    self.session.undo()?;
                } else {
                    self.session.redo()?;
                }
                self.tools.reset_cursor();
                if matches!(self.tools.page, Page::Calibrate | Page::Add) {
                    self.tools.back();
                }
                let (undo, redo) = self.session.history();
                self.message = self.lang.history(undo, redo);
            }
            KeyCode::Char('g') if k.modifiers.contains(KeyModifiers::CONTROL) => {
                self.session.set_locks(Default::default())?;
            }
            KeyCode::F(7) => self.swap()?,
            KeyCode::Char('v' | 'V') if matches!(self.tools.page, Page::Board | Page::Scenes) => {
                self.tools.open(Page::Scenes);
            }
            KeyCode::F(n @ 10..=12) => self.choose_scene(usize::from(n - 10))?,
            KeyCode::Char(n @ '1'..='3') if self.tools.page == Page::Scenes => {
                self.choose_scene(n as usize - '1' as usize)?
            }

            KeyCode::Char('n' | 'N') | KeyCode::F(8) => self
                .session
                .set_matching(!self.session.comparison().enabled),
            KeyCode::Char('h' | 'H') if self.tools.page != Page::Jam => {
                self.tools.open(Page::Performance)
            }
            KeyCode::F(9) => self.tools.open(Page::Performance),
            KeyCode::Char('a' | 'A') if self.tools.page == Page::Board => {
                if self.session.alternate().is_none() {
                    self.swap()?;
                }
                self.tools.open(Page::Compare);
            }
            KeyCode::Esc if self.tools.page != Page::Board => self.tools.back(),
            KeyCode::Esc | KeyCode::Char('q' | 'Q') => return Ok(true),
            KeyCode::Char(' ') if k.kind == KeyEventKind::Press => self.toggle()?,
            KeyCode::Char('+' | '=') => self.session.change(3, Some(1))?,
            KeyCode::Char('-') => self.session.change(3, Some(-1))?,
            KeyCode::Char('b' | 'B') if self.tools.page != Page::Jam => {
                self.session.set_bypassed(!self.session.bypassed());
                if self.tools.page == Page::Calibrate {
                    self.tools.back();
                }
            }
            KeyCode::Char('g' | 'G') => {
                if self.tools.page == Page::Calibrate {
                    if let Some(report) = self.session.calibration_report() {
                        let level = report
                            .level_db(self.session.board().level_db)
                            .ok_or(self.lang.weak_signal())?;
                        self.edit(Edit::Global(Global::Level, Change::Set(level)))?;
                    }
                } else {
                    self.session.begin_calibration()?;
                    self.tools.page = Page::Calibrate;
                }
            }
            KeyCode::Char('i' | 'I') if self.tools.page == Page::Calibrate => {
                let report = self
                    .session
                    .calibration_report()
                    .ok_or(self.lang.measuring())?;
                let input = report.input_db().ok_or(self.lang.input_problem())?;
                self.edit(Edit::Global(Global::Input, Change::Set(input)))?;
            }
            KeyCode::Char('w' | 'W') if matches!(self.tools.page, Page::Board | Page::Routing) => {
                self.tools.open(Page::Routing)
            }
            KeyCode::Char('d' | 'D') if matches!(self.tools.page, Page::Board | Page::Setlist) => {
                self.tools.open(Page::Setlist)
            }
            KeyCode::Char('x' | 'X') => self.tools.open(Page::Chain),
            KeyCode::Char('u' | 'U')
                if matches!(self.tools.page, Page::Board | Page::Jam | Page::Looper) =>
            {
                self.tools.open(Page::Looper)
            }
            KeyCode::Char('j' | 'J') => self.tools.open(Page::Jam),
            KeyCode::Char('l' | 'L') => self.browse(settings)?,
            KeyCode::Char('s' | 'S') => self.tools.begin_save(&self.session.board().name),
            KeyCode::Char('t' | 'T') => {
                self.session.toggle_tuner();
                self.tools.page = Page::Jam;
            }
            KeyCode::Char('r' | 'R') => self.record(settings)?,
            KeyCode::F(n @ 2..=5) => self.recall(library::slot(&settings.home, n as usize - 1)?)?,
            KeyCode::Char(n @ '0'..='9') => {
                let index = (n as usize - '0' as usize + 9) % 10;
                self.recall(factory(index))?;
                self.tools.visit(library::Entry::Factory(index));
            }
            _ if self.tools.page != Page::Board => self.tool_key(k, settings)?,
            KeyCode::Char('f' | 'F') => self.deck.compact = !self.deck.compact,
            KeyCode::Tab | KeyCode::BackTab => {
                self.deck.knob = cycle(self.deck.knob, 4, k.code == KeyCode::Tab)
            }
            KeyCode::Char('[' | '{') => self.session.change(self.deck.knob, Some(-1))?,
            KeyCode::Char(']' | '}') => self.session.change(self.deck.knob, Some(1))?,
            KeyCode::Char('e' | 'E') => self.session.change(2, None)?,
            KeyCode::Enter => self.session.change(self.deck.knob, None)?,
            KeyCode::Up | KeyCode::Down if !self.session.inputs().is_empty() => {
                self.message.clear();
                let i = cycle(
                    self.session.input().index,
                    self.session.inputs().len(),
                    k.code == KeyCode::Down,
                );
                self.session.select_input(i, None)?;
            }
            KeyCode::Left | KeyCode::Right if !self.session.outputs().is_empty() => {
                self.message.clear();
                let i = cycle(
                    self.session.output().index,
                    self.session.outputs().len(),
                    k.code == KeyCode::Right,
                );
                self.session.select_output(i, None)?;
            }
            KeyCode::Char('p' | 'P') if !self.session.outputs().is_empty() => {
                self.message.clear();
                let channel = cycle(
                    self.session.output().channel,
                    self.session.outputs()[self.session.output().index]
                        .channels
                        .div_ceil(2),
                    true,
                );
                self.session
                    .select_output(self.session.output().index, Some(channel))?;
            }
            KeyCode::Char('c' | 'C') if !self.session.inputs().is_empty() => {
                self.message.clear();
                let channel = cycle(
                    self.session.input().channel,
                    self.session.inputs()[self.session.input().index].channels,
                    true,
                );
                self.session
                    .select_input(self.session.input().index, Some(channel))?;
            }

            _ => {}
        }
        Ok(false)
    }
}
