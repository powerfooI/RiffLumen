//! Hold routing changes outside the session until the entire graph is ready.
use super::*;
use rifflumen::session::PreparedTone;

impl Rig {
    pub(super) fn draft_route(&mut self, control: RouteControl, change: Change) -> Result<()> {
        if let Some(draft) = &mut self.draft {
            Edit::Route(control, change).apply_to(draft, self.session.format().rate)?;
        }
        Ok(())
    }

    pub(super) fn commit_route(&mut self) -> Result<()> {
        let Some(board) = self.draft.clone() else {
            return Ok(());
        };
        if board == *self.session.board() || board.lanes[1].is_empty() {
            return Ok(());
        }
        // The merge control moves pedals across the A/POST boundary.
        // Keep the same pedal selected on either side of that boundary.
        let old_len = self.session.board().lanes[0].len();
        let new_len = board.lanes[0].len();
        self.prepare(
            move |format| PreparedTone::new(board, format),
            move |r, tone| {
                r.session.apply_prepared(tone)?;
                if let Some(slot) = &mut r.selected {
                    if matches!(slot.lane, 0 | 2) {
                        let absolute = slot.index + if slot.lane == 2 { old_len } else { 0 };
                        *slot = if absolute < new_len {
                            Slot {
                                lane: 0,
                                index: absolute,
                            }
                        } else {
                            Slot {
                                lane: 2,
                                index: absolute - new_len,
                            }
                        };
                    }
                }
                r.set_page(Page::Parameters);
                Ok(())
            },
        )
    }

    pub(super) fn move_merge(&mut self, earlier: bool) -> Result<()> {
        let Some(b) = self.draft.as_mut() else {
            return Ok(());
        };
        let count = b.lanes[0].len();
        let (from, to) = if earlier && count > b.shared_slots() {
            (
                Slot {
                    lane: 0,
                    index: count - 1,
                },
                Slot { lane: 2, index: 0 },
            )
        } else if !earlier && !b.lanes[2].is_empty() {
            (
                Slot { lane: 2, index: 0 },
                Slot {
                    lane: 0,
                    index: count,
                },
            )
        } else {
            return Ok(());
        };
        Edit::Move { from, to }.apply_to(b, self.session.format().rate)?;
        Ok(())
    }
    pub fn exact_route(&mut self, c: RouteControl, text: &str) -> Result<()> {
        let spec = c.spec(self.draft.as_ref().ok_or("No routing draft")?);
        let n = text
            .trim()
            .parse::<i16>()
            .ok()
            .filter(|n| (spec.min..=spec.max).contains(n))
            .ok_or(self.text("Enter a whole number in range.", "请输入范围内的整数。"))?;
        self.act(Action::Draft(c, Change::Set(n)))
    }
}
