//! Structural edits keep pedal state and the shared split together.
use crate::{
    preset::{Pedal, Preset, MAX_PEDALS},
    Result,
};

/// A zero-based position within one of the three signal paths.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Slot {
    pub lane: usize,
    pub index: usize,
}

impl Slot {
    pub fn pedal(self, board: &Preset) -> Option<&Pedal> {
        board.lanes.get(self.lane)?.get(self.index)
    }

    pub(super) fn pedal_mut(self, board: &mut Preset) -> Result<&mut Pedal> {
        board
            .lanes
            .get_mut(self.lane)
            .and_then(|lane| lane.get_mut(self.index))
            .ok_or_else(|| "Invalid effect slot".into())
    }

    /// Check the target before a frontend opens a picker for a new pedal.
    pub fn check_insert(self, board: &Preset) -> Result<()> {
        if board.pedals().count() >= MAX_PEDALS {
            return Err(crate::Diagnostic::PedalLimit.into());
        }
        self.check_gap(board)
    }

    /// Insert before the indicated pedal, or append at the end of the path.
    pub fn insert(self, board: &mut Preset, pedal: Pedal) -> Result<()> {
        self.check_insert(board)?;
        if self.lane == 0 {
            // Do not silently grow an oversized legacy prefix on insertion.
            board.routing.prefix = board.shared_slots() as u8;
        }
        board.lanes[self.lane].insert(self.index, pedal);
        Ok(())
    }

    pub fn remove(self, board: &mut Preset) -> Result<Pedal> {
        self.pedal(board).ok_or("Invalid source pedal")?;
        let removed = board.lanes[self.lane].remove(self.index);
        if self.lane == 0 {
            board.routing.prefix = board.shared_slots() as u8;
        }
        Ok(removed)
    }

    fn check_gap(self, board: &Preset) -> Result<()> {
        if board
            .lanes
            .get(self.lane)
            .is_none_or(|lane| self.index > lane.len())
        {
            return Err("Invalid insertion point".into());
        }
        Ok(())
    }

    /// Resolve a gap on the original board to its position after removing
    /// this pedal. The same computation drives both preview and commit.
    pub fn destination(self, mut gap: Slot) -> Slot {
        if self.lane == gap.lane && self.index < gap.index {
            gap.index -= 1;
        }
        gap
    }

    /// Both indices refer to the original board. Validate before removing
    /// anything, then return the moved pedal's new position.
    pub fn move_to(self, board: &mut Preset, gap: Slot) -> Result<Slot> {
        self.pedal(board).ok_or("Invalid source pedal")?;
        gap.check_gap(board)?;
        let gap = self.destination(gap);
        if self != gap {
            // Same-lane moves keep the split at its original position.
            let shared = board.shared_slots();
            let pedal = board.lanes[self.lane].remove(self.index);
            board.lanes[gap.lane].insert(gap.index, pedal);
            if self.lane == 0 || gap.lane == 0 {
                board.routing.prefix = shared.min(board.lanes[0].len()) as u8;
            }
        }
        Ok(gap)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::preset::Kind;

    #[test]
    fn moving_between_gaps_keeps_the_complete_pedal_and_rejects_bad_targets() {
        let mut board = crate::preset::factory(9);
        let mut capture = Pedal::asset(Kind::Nam, "amp.nam".into()).with(&[-6, 2]);
        capture.midi[0] = Some(21);
        capture.enabled = false;
        let first = Slot { lane: 0, index: 0 };
        first.insert(&mut board, capture.clone()).unwrap();
        let end = first
            .move_to(&mut board, Slot { lane: 0, index: 3 })
            .unwrap();
        assert_eq!(end.index, 2);
        let next = end.move_to(&mut board, Slot { lane: 1, index: 1 }).unwrap();
        assert_eq!(next.pedal(&board), Some(&capture));
        let unchanged = board.clone();
        assert!(next
            .move_to(&mut board, Slot { lane: 2, index: 99 })
            .is_err());
        assert_eq!(board, unchanged);
    }

    #[test]
    fn an_oversized_legacy_prefix_does_not_swallow_a_new_pedal() -> Result<()> {
        let mut p = crate::preset::factory(5);
        p.routing.prefix = 8;
        p.validate()?;
        assert_eq!(p.shared_slots(), 2);
        Slot { lane: 0, index: 2 }.insert(&mut p, Pedal::new(Kind::Tilt))?;
        assert_eq!(p.routing.prefix, 2);
        Ok(())
    }

    #[test]
    fn cross_lane_move_clamps_the_shared_count_without_losing_scene_or_cc() -> Result<()> {
        let mut p = crate::preset::factory(5);
        p.routing.prefix = 2;
        p.lanes[0][0].bind(0, 47);
        p.seed_scenes()?;
        let original = p.lanes[0][0].clone();
        let a = Slot { lane: 0, index: 0 };
        let end = a.move_to(&mut p, Slot { lane: 0, index: 2 })?;
        assert_eq!(p.routing.prefix, 2);
        let post = end.move_to(&mut p, Slot { lane: 2, index: 0 })?;
        assert_eq!(p.routing.prefix, 1);
        assert_eq!(post.pedal(&p), Some(&original));
        post.move_to(&mut p, a)?;
        assert_eq!(p.routing.prefix, 1);
        p.validate()
    }
}
