//! Keyboard editing of the selected chain and effect bank.
use super::{cycle, KeyCode, KeyEvent, KeyModifiers, Page::*, Panel, Settings};
use crate::terminal_text::TerminalText;
use rifflumen::{
    editor::{AssetTarget, Binding, Change, Edit, ExpressionEnd, Global, Slot},
    preset::Kind,
    Result,
};

impl Panel {
    pub(super) fn chain_key(&mut self, k: KeyEvent, s: &Settings) -> Result<()> {
        let t = &mut self.tools;
        let lane = t.lane;
        let board = self.session.board();
        let path = &board.lanes[lane];
        let count = path.len();
        let row = t.row;
        let idx = row.saturating_sub(1);
        let slot = Slot { lane, index: idx };
        let knob = t.param;
        match k.code {
            KeyCode::Char('z' | 'Z') if row > 0 => {
                if s.midi.is_none() {
                    return Err(self.lang.midi_disabled().into());
                }
                t.midi.learn = Some(if k.code == KeyCode::Char('Z') {
                    Binding::Switch(slot)
                } else {
                    Binding::Parameter {
                        slot,
                        parameter: knob,
                    }
                });
                self.message = self.lang.midi_learn().into();
            }
            KeyCode::Char('y' | 'Y') if row > 0 => {
                let end = if k.code == KeyCode::Char('Y') {
                    ExpressionEnd::Toe
                } else {
                    ExpressionEnd::Heel
                };
                self.edit(Edit::Expression {
                    slot,
                    parameter: knob,
                    end,
                })?;
            }
            KeyCode::Char('u' | 'U') if row > 0 => self.edit(Edit::ClearBindings(slot))?,
            KeyCode::Char('V') if row > 0 => {
                let dest = cycle(lane, 3, true);
                let at = Slot {
                    lane: dest,
                    index: board.lanes[dest].len(),
                };
                self.move_fx(slot, at)?;
            }
            KeyCode::Char('v' | 'V') => t.select(cycle(t.lane, 3, true), 0),
            KeyCode::Up | KeyCode::Down => {
                t.row = cycle(row, count + 1, k.code == KeyCode::Down);
                t.param = 0;
            }
            KeyCode::Tab | KeyCode::BackTab => {
                let n = if row == 0 {
                    Global::ALL.len()
                } else {
                    path[idx].kind.parameters().len()
                };
                t.param = cycle(knob, n, k.code == KeyCode::Tab);
            }
            KeyCode::Char('a' | 'A') => {
                Slot { lane, index: row }.check_insert(board)?;
                t.page = Add;
                t.index = 0;
            }
            KeyCode::Char('d' | 'D') | KeyCode::Delete if row > 0 => {
                self.edit(Edit::Remove(slot))?;
                self.tools.row = row.min(count - 1);
                self.tools.param = 0;
            }
            KeyCode::Char('<' | ',' | '>' | '.') if row > 0 => {
                let gap = if matches!(k.code, KeyCode::Char('<' | ',')) {
                    idx.saturating_sub(1)
                } else {
                    (idx + 2).min(count)
                };
                self.move_fx(slot, Slot { lane, index: gap })?;
            }
            KeyCode::Enter if row > 0 => self.edit(Edit::Toggle(slot))?,
            KeyCode::Left | KeyCode::Right | KeyCode::Char('[' | ']' | '{' | '}') => {
                let dir = if matches!(k.code, KeyCode::Right | KeyCode::Char(']' | '}')) {
                    1_i16
                } else {
                    -1
                };
                let step = if k.modifiers.contains(KeyModifiers::SHIFT)
                    || matches!(k.code, KeyCode::Char('{' | '}'))
                {
                    dir * 5
                } else {
                    dir
                };
                let edit = if row == 0 {
                    Edit::Global(Global::ALL[knob], Change::Steps(step))
                } else {
                    Edit::AdjustParameter {
                        slot,
                        parameter: knob,
                        steps: step,
                    }
                };
                self.edit(edit)?;
            }
            KeyCode::Char('i' | 'I') => {
                let (target, kind) = AssetTarget::for_selection(board, (row > 0).then_some(slot));
                t.asset_target = target;
                t.collection = 0;
                t.category = if kind == Kind::Ir { 2 } else { 1 };
                t.library_return = Chain;
                t.page = Library;
                t.refresh(s)?;
            }
            _ => {}
        }
        Ok(())
    }
    pub(super) fn add_key(&mut self, k: KeyCode, s: &Settings) -> Result<()> {
        let t = &mut self.tools;
        match k {
            KeyCode::Up | KeyCode::Down => {
                t.index = cycle(t.index, Kind::ALL.len(), k == KeyCode::Down)
            }
            KeyCode::Enter => {
                let kind = Kind::ALL[t.index];
                let at = Slot {
                    lane: t.lane,
                    index: t.row,
                };
                self.insert_fx(at, kind, s)?;
            }
            _ => {}
        }
        Ok(())
    }
}
