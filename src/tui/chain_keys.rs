//! Keyboard editing of the selected chain and effect bank.
use super::{cycle, midi::Learn, KeyCode, KeyEvent, KeyModifiers, Page::*, Panel, Settings};
use rifflumen::{
    editor::{AssetTarget, Slot},
    preset::{Kind, MAX_PEDALS},
    Result,
};

impl Panel {
    pub(super) fn chain_key(&mut self, k: KeyEvent, s: &Settings) -> Result<()> {
        let t = &mut self.tools;
        let lane = t.lane;
        let count = self.session.board().lanes[lane].len();
        let board = self.session.board();
        let path = &board.lanes[lane];
        let row = t.row;
        let idx = row.saturating_sub(1);
        let knob = t.param;
        match k.code {
            KeyCode::Char('z' | 'Z') if row > 0 => {
                if s.midi.is_none() {
                    return Err(self.lang.midi_disabled().into());
                }
                t.midi.learn = Some(if k.code == KeyCode::Char('Z') {
                    Learn::Switch
                } else {
                    Learn::Parameter(knob)
                });
                self.message = self.lang.midi_learn().into();
            }
            KeyCode::Char('y' | 'Y') if row > 0 => {
                let mut next = board.clone();
                let fx = &mut next.lanes[lane][idx];
                if fx.cc(knob).is_none() {
                    return Err(self.lang.cc_first().into());
                }
                let spec = fx.kind.parameters()[knob];
                let ends = fx.expression[knob].get_or_insert([spec.min, spec.max]);
                ends[usize::from(k.code == KeyCode::Char('Y'))] = fx.values[knob];
                self.message = self.lang.expression(ends[0], ends[1]);
                self.apply(next)?;
            }
            KeyCode::Char('u' | 'U') if row > 0 => {
                let mut next = board.clone();
                next.lanes[lane][idx].midi = [None; 4];
                next.lanes[lane][idx].extra_midi.fill(None);
                next.lanes[lane][idx].expression.fill(None);
                self.apply(next)?;
            }
            KeyCode::Char('V') if row > 0 => {
                let dest = cycle(lane, 3, true);
                let at = Slot {
                    lane: dest,
                    index: board.lanes[dest].len(),
                };
                self.move_fx(Slot { lane, index: idx }, at)?;
            }
            KeyCode::Char('v' | 'V') => t.select(cycle(t.lane, 3, true), 0),
            KeyCode::Up | KeyCode::Down => {
                t.row = cycle(row, count + 1, k.code == KeyCode::Down);
                t.param = 0;
            }
            KeyCode::Tab | KeyCode::BackTab => {
                let n = if row == 0 {
                    3
                } else {
                    path[idx].kind.parameters().len()
                };
                t.param = cycle(knob, n, k.code == KeyCode::Tab);
            }
            KeyCode::Char('a' | 'A') => {
                if self.session.board().pedals().count() >= MAX_PEDALS {
                    return Err(self.lang.pedal_limit().into());
                }
                t.page = Add;
                t.index = 0;
            }
            KeyCode::Char('d' | 'D') | KeyCode::Delete if row > 0 => {
                let mut next = board.clone();
                Slot { lane, index: idx }.remove(&mut next)?;
                self.apply(next)?;
                self.tools.row = row.min(count - 1);
                self.tools.param = 0;
            }
            KeyCode::Char('<' | ',' | '>' | '.') if row > 0 => {
                let gap = if matches!(k.code, KeyCode::Char('<' | ',')) {
                    idx.saturating_sub(1)
                } else {
                    (idx + 2).min(count)
                };
                self.move_fx(Slot { lane, index: idx }, Slot { lane, index: gap })?;
            }
            KeyCode::Enter if row > 0 => {
                let mut next = board.clone();
                next.lanes[lane][idx].enabled = !path[idx].enabled;
                self.apply(next)?;
            }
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
                let mut next = board.clone();
                if row == 0 {
                    match knob {
                        0 => next.input_db = (next.input_db + step).clamp(-24, 24),
                        1 => next.level_db = (next.level_db + step).clamp(-48, 24),
                        _ => next.blend = (next.blend as i16 + step).clamp(0, 100) as u8,
                    }
                } else {
                    let fx = &mut next.lanes[lane][idx];
                    let p = fx.kind.parameters()[knob];
                    fx.set(knob, fx.values[knob] + step * p.step);
                }
                self.apply(next)?;
            }
            KeyCode::Char('i' | 'I') => {
                let selected = row
                    .checked_sub(1)
                    .and_then(|i| path.get(i))
                    .map(|fx| fx.kind);
                t.asset_target = if selected.is_some_and(|k| {
                    k.needs_file()
                        || matches!(k, Kind::Brit2204 | Kind::V30 | Kind::Stack | Kind::Speaker)
                }) {
                    AssetTarget::Replace(idx)
                } else {
                    AssetTarget::Auto
                };
                t.shelf.filter = 0;
                t.category = if matches!(selected, Some(Kind::Ir | Kind::V30 | Kind::Speaker)) {
                    2
                } else {
                    1
                };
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
