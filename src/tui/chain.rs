//! Pointer gestures are frontend state. Only a completed drop edits a preset.
use super::{
    cycle,
    workbench::{Page, Tools},
    Hit, KeyCode, MouseButton, MouseEventKind, Panel, Settings,
};
use crossterm::event::MouseEvent;
use ratatui_core::layout::Rect;
use rifflumen::{
    editor::{AssetTarget, Slot},
    preset::{Kind, Pedal, Preset, MAX_PEDALS},
    Result,
};

#[derive(Default)]
pub(super) struct Chain {
    pub first: [usize; 3],
    pub drag: Option<Drag>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Source {
    New(Kind),
    Existing(Slot),
}

#[derive(Clone, Copy)]
pub(super) struct Drag {
    pub source: Source,
    origin: (u16, u16),
    pub moved: bool,
    pub gap: Option<Slot>,
}

impl Drag {
    pub fn kind(self, board: &Preset) -> Option<Kind> {
        match self.source {
            Source::New(k) => Some(k),
            Source::Existing(slot) => slot.pedal(board).map(|fx| fx.kind),
        }
    }

    pub fn destination(self) -> Option<Slot> {
        self.gap.map(|gap| match self.source {
            Source::Existing(from) => from.destination(gap),
            Source::New(_) => gap,
        })
    }
}

impl Tools {
    pub fn select(&mut self, lane: usize, row: usize) {
        self.lane = lane;
        self.row = row;
        self.param = 0;
    }
}

impl Panel {
    pub(super) fn insert_fx(&mut self, at: Slot, kind: Kind, s: &Settings) -> Result<()> {
        if self.session.board().pedals().count() >= MAX_PEDALS {
            return Err(self.lang.pedal_limit().into());
        }
        if kind.needs_file() {
            let t = &mut self.tools;
            t.select(at.lane, at.index);
            t.asset_target = AssetTarget::Insert(at.index);
            t.change_category(if kind == Kind::Nam { 1 } else { 2 });
            t.library_return = Page::Chain;
            t.page = Page::Library;
            return t.refresh(s);
        }
        let mut next = self.session.board().clone();
        at.insert(&mut next, Pedal::new(kind))?;
        self.apply(next)?;
        self.tools.page = Page::Chain;
        self.tools.select(at.lane, at.index + 1);
        Ok(())
    }

    pub(super) fn move_fx(&mut self, from: Slot, gap: Slot) -> Result<()> {
        let mut next = self.session.board().clone();
        let to = from.move_to(&mut next, gap)?;
        if to != from {
            self.apply(next)?;
        }
        if self.tools.lane == from.lane && self.tools.row == from.index + 1 {
            self.tools.lane = to.lane;
            self.tools.row = to.index + 1;
        } else {
            self.tools.select(to.lane, to.index + 1);
        }
        Ok(())
    }

    fn gap_at(&self, hit: Option<(Rect, Hit)>, col: u16) -> Option<Slot> {
        let (area, action) = hit?;
        match action {
            Hit::Pedal(mut slot) => {
                if slot.pedal(self.session.board()).is_some() && col >= area.x + area.width / 2 {
                    slot.index += 1;
                }
                Some(slot)
            }
            Hit::Lane(lane) => Some(Slot {
                lane,
                index: self.session.board().lanes[lane].len(),
            }),
            _ => None,
        }
    }

    fn release_fx(&mut self, drag: Drag, s: &Settings) -> Result<()> {
        if drag.moved {
            if let Some(at) = drag.gap {
                match drag.source {
                    Source::New(k) => self.insert_fx(at, k, s)?,
                    Source::Existing(from) => self.move_fx(from, at)?,
                }
            }
            return Ok(());
        }
        match drag.source {
            Source::New(k) => self.insert_fx(
                Slot {
                    lane: self.tools.lane,
                    index: self.tools.row,
                },
                k,
                s,
            ),
            Source::Existing(slot) => {
                let t = &mut self.tools;
                if t.lane == slot.lane && t.row == slot.index + 1 {
                    self.chain_key(KeyCode::Enter.into(), s)?;
                } else {
                    t.select(slot.lane, slot.index + 1);
                }
                Ok(())
            }
        }
    }

    /// Called even when the pointer is outside a hit box, so a release over
    /// the footer or a different control always ends and cancels the drag.
    pub(super) fn chain_mouse(&mut self, m: MouseEvent, s: &Settings) -> Option<Result<()>> {
        use MouseEventKind::*;
        let pos = (m.column, m.row);
        let hit = self
            .deck
            .hits
            .iter()
            .rev()
            .find(|(r, _)| r.contains(pos.into()))
            .copied();
        let action = hit.map(|(_, h)| h);
        match m.kind {
            Drag(MouseButton::Left) | Up(MouseButton::Left) => {
                let mut drag = self.tools.chain.drag.take()?;
                let previous = (drag.moved, drag.gap);
                drag.moved |= pos != drag.origin;
                drag.gap = self.gap_at(hit, m.column);
                if matches!(m.kind, Up(_)) {
                    return Some(self.release_fx(drag, s));
                }
                self.tools.chain.drag = Some(drag);
                if let Some(Hit::Edge(lane, first)) = action {
                    self.tools.chain.first[lane] = first;
                } else if previous == (drag.moved, drag.gap) {
                    // Motion within one insertion zone does not change the view.
                    return None;
                }
            }
            Down(MouseButton::Left) => {
                self.tools.chain.drag = None;
                let source = match action? {
                    Hit::Bank(k) => Source::New(k),
                    Hit::Pedal(slot) if slot.pedal(self.session.board()).is_some() => {
                        Source::Existing(slot)
                    }
                    Hit::Pedal(slot) => {
                        self.tools.select(slot.lane, slot.index);
                        self.message = self.lang.append_hint().into();
                        return Some(Ok(()));
                    }
                    Hit::Edge(lane, first) => {
                        self.tools.chain.first[lane] = first;
                        self.tools.select(lane, first + 1);
                        return Some(Ok(()));
                    }
                    _ => return None,
                };
                self.tools.chain.drag = Some(self::Drag {
                    source,
                    origin: pos,
                    moved: false,
                    gap: None,
                });
            }
            ScrollUp | ScrollDown if self.tools.chain.drag.is_none() => {
                let lane = match action? {
                    Hit::Pedal(slot) => slot.lane,
                    Hit::Lane(lane) | Hit::Edge(lane, _) => lane,
                    _ => return None,
                };
                let row = if self.tools.lane == lane {
                    self.tools.row
                } else {
                    0
                };
                let n = self.session.board().lanes[lane].len();
                self.tools
                    .select(lane, cycle(row, n + 1, m.kind == ScrollDown));
            }
            Down(MouseButton::Right) if self.tools.chain.drag.take().is_some() => {}
            _ => return None,
        }
        Some(Ok(()))
    }
}
