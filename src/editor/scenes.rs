//! Scene edits change stored snapshots. Session recall separately handles tails.
use crate::{preset::Preset, Diagnostic, Result};

pub(super) fn require(board: &Preset, index: usize) -> Result<()> {
    board
        .scenes
        .get(index)
        .and_then(Option::as_ref)
        .ok_or(Diagnostic::EmptyScene)?;
    Ok(())
}

#[derive(Debug, Clone, Copy)]
pub enum SceneEdit {
    Seed,
    Store(usize),
    Clear(usize),
    Unbind(usize),
    CycleBinding { scene: usize, forward: bool },
}

impl SceneEdit {
    pub(super) fn apply(self, board: &mut Preset) -> Result<Option<u8>> {
        match self {
            Self::Seed => board.seed_scenes()?,
            Self::Store(i) => board.store_scene(i)?,
            Self::Clear(i) => board.clear_scene(i)?,
            Self::Unbind(i) => {
                require(board, i)?;
                board.scene_cc[i] = None;
            }
            Self::CycleBinding { scene, forward } => {
                require(board, scene)?;
                let step = if forward { 1 } else { -1 };
                let start =
                    board.scene_cc[scene].map_or(80 + scene as i16, |cc| i16::from(cc) + step);
                let number = (0..120)
                    .map(|n| (start + n * step).rem_euclid(120) as u8)
                    .find(|&v| board.scene_cc_available(scene, v))
                    .ok_or(Diagnostic::ControllerConflict)?;
                board.scene_cc[scene] = Some(number);
                return Ok(Some(number));
            }
        }
        Ok(None)
    }
}
