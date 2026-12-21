//! Place an external model or impulse response in a signal path.
use super::Slot;
use crate::{
    preset::{Kind, Pedal, Preset},
    Result,
};
use std::path::PathBuf;

/// Explicit indices address individual captures in a stacked model chain.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum AssetTarget {
    /// Replace the first suitable pedal, or place a new one next to the amp.
    #[default]
    Auto,
    Insert(usize),
    Replace(usize),
}

impl AssetTarget {
    /// Resolve automatic placement before displaying or applying a file edit.
    pub fn resolve(self, effects: &[Pedal], kind: Kind) -> Self {
        match self {
            AssetTarget::Auto => {
                if let Some(i) = effects.iter().position(|x| {
                    x.kind == kind
                        || (kind == Kind::Nam && x.kind.is_head())
                        || (kind == Kind::Ir && matches!(x.kind, Kind::V30 | Kind::Speaker))
                }) {
                    AssetTarget::Replace(i)
                } else if kind == Kind::Ir {
                    AssetTarget::Insert(
                        effects
                            .iter()
                            .position(|x| x.kind.is_head())
                            .map_or(effects.len(), |i| i + 1),
                    )
                } else {
                    AssetTarget::Insert(
                        effects
                            .iter()
                            .position(|x| matches!(x.kind, Kind::Ir | Kind::V30 | Kind::Speaker))
                            .unwrap_or(effects.len()),
                    )
                }
            }
            target => target,
        }
    }

    /// Suggest a file type and replacement target when browsing from a selection.
    /// Combined amp effects use automatic placement, as on an unselected path.
    pub fn for_selection(board: &Preset, selected: Option<Slot>) -> (Self, Kind) {
        if let Some(slot) = selected {
            match slot.pedal(board).map(|fx| fx.kind) {
                Some(Kind::Ir | Kind::V30 | Kind::Speaker) => {
                    return (Self::Replace(slot.index), Kind::Ir)
                }
                Some(Kind::Nam | Kind::Brit2204 | Kind::Stack) => {
                    return (Self::Replace(slot.index), Kind::Nam)
                }
                _ => {}
            }
        }
        (Self::Auto, Kind::Nam)
    }
}

/// Load a file pedal into a working copy. Returns the initial trim in dB.
pub fn load_asset(
    p: &mut Preset,
    lane: usize,
    target: AssetTarget,
    kind: Kind,
    path: PathBuf,
    rate: u32,
) -> Result<i16> {
    Ok(load_asset_with_info(p, lane, target, kind, path, rate)?.0)
}

/// Report exact IR repetition from the same decode used for the level estimate.
pub fn load_asset_with_info(
    p: &mut Preset,
    lane: usize,
    target: AssetTarget,
    kind: Kind,
    path: PathBuf,
    rate: u32,
) -> Result<(i16, Option<crate::IrInfo>)> {
    if !kind.needs_file() {
        return Err("Not a file-based effect".into());
    }
    let effects = p.lanes.get(lane).ok_or("Invalid lane")?;
    let target = target.resolve(effects, kind);
    let (trim, info) = if kind == Kind::Ir {
        let (trim, info) = crate::cabinet::trim(&path, rate)?;
        (trim, Some(info))
    } else {
        (0, None)
    };
    let mut fx = Pedal::asset(kind, path).with(&[trim]);
    match target {
        AssetTarget::Insert(index) => Slot { lane, index }.insert(p, fx)?,
        AssetTarget::Replace(i) if i < effects.len() => {
            if effects[i].kind == kind {
                fx.midi = effects[i].midi;
                fx.extra_midi = effects[i].extra_midi;
                fx.expression = effects[i].expression;
                fx.scenes.clone_from(&effects[i].scenes);
                for (index, v) in fx.values.iter_mut().enumerate() {
                    if !kind.choices(index).is_empty() {
                        *v = effects[i].values[index];
                    }
                }
            }
            p.lanes[lane][i] = fx;
        }
        _ => return Err("Invalid effect slot".into()),
    }
    Ok((trim, info))
}
