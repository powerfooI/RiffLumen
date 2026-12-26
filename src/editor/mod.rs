//! Frontend-independent preset editing on the control thread.
mod assets;
mod bindings;
mod chain;
mod macros;
mod parameter;
mod routing;
mod scenes;

pub use assets::{load_asset, load_asset_with_info, AssetTarget};
pub use bindings::{control, Binding, ExpressionEnd};
pub use chain::Slot;
pub use macros::{Dials, Macro};
pub use parameter::{Change, Global};
pub use routing::{Bus, RouteControl};
pub use scenes::SceneEdit;

use crate::{
    preset::{Kind, Pedal, Preset},
    IrInfo, Result,
};
use std::path::PathBuf;

/// An edit addresses the current graph. Slot indices are zero-based.
/// For moves, `to` is an insertion gap on the original board.
#[derive(Debug)]
pub enum Edit {
    Insert {
        at: Slot,
        kind: Kind,
    },
    Remove(Slot),
    Duplicate(Slot),
    Replace {
        slot: Slot,
        kind: Kind,
    },
    Move {
        from: Slot,
        to: Slot,
    },
    Toggle(Slot),
    PickResponse(Slot, bool),
    Voicing(Slot, crate::dsp::peq::Voicing),
    /// Both axes of a dragged point must reach the monitor in the same block.
    ParameterPair {
        slot: Slot,
        parameter: usize,
        values: [i16; 2],
    },
    AdjustParameter {
        slot: Slot,
        parameter: usize,
        steps: i16,
    },
    Parameter {
        change: Change,
        slot: Slot,
        parameter: usize,
    },
    Global(Global, Change),
    Route(RouteControl, Change),
    Macro {
        control: Macro,
        delta: Option<i16>,
    },
    LoadAsset {
        lane: usize,
        target: AssetTarget,
        kind: Kind,
        path: PathBuf,
    },
    Bind {
        target: Binding,
        number: u8,
    },
    Unbind(Binding),
    ClearBindings(Slot),
    Expression {
        slot: Slot,
        parameter: usize,
        end: ExpressionEnd,
    },
    Control {
        number: u8,
        value: u8,
    },
    Scene(SceneEdit),
}

/// Optional information for the frontend after a successful edit.
#[derive(Debug, PartialEq, Eq)]
pub enum Feedback {
    /// A session batch made no change and has no feedback to display.
    Unchanged,
    None,
    Bound(u8),
    Expression([i16; 2]),
    Loaded {
        kind: Kind,
        trim: i16,
        info: Option<IrInfo>,
    },
}

impl Edit {
    /// Apply to a working copy only. A live frontend should use Session::edit
    /// so validation, graph preparation and undo history are committed together.
    pub fn apply_to(self, board: &mut Preset, rate: u32) -> Result<Feedback> {
        match self {
            Self::Insert { at, kind } => {
                if kind.needs_file() {
                    return Err("Use LoadAsset for a file-based effect".into());
                }
                at.insert(board, Pedal::new(kind))?;
            }
            Self::Duplicate(slot) => {
                let pedal = slot.pedal(board).ok_or("Invalid effect slot")?.clone();
                let dest = Slot {
                    index: slot.index + 1,
                    ..slot
                };
                dest.insert(board, pedal)?;
                // A copy should not start responding to the original's MIDI controls.
                dest.clear_bindings(board)?;
            }
            Self::Replace { slot, kind } => {
                if kind.needs_file() {
                    return Err("Use LoadAsset for a file-based effect".into());
                }
                let fx = slot.pedal_mut(board)?;
                let enabled = fx.enabled;
                *fx = Pedal::new(kind);
                fx.enabled = enabled;
            }
            Self::Remove(slot) => {
                slot.remove(board)?;
            }
            Self::Move { from, to } => {
                from.move_to(board, to)?;
            }
            Self::Toggle(slot) => {
                let fx = slot.pedal_mut(board)?;
                fx.enabled = !fx.enabled;
            }
            Self::PickResponse(slot, enabled) => {
                let fx = slot.pedal_mut(board)?;
                if !fx.kind.supports_pick_response() {
                    return Err("Pick response unavailable for this pedal".into());
                }
                fx.pick_response = enabled;
            }
            Self::Voicing(slot, config) => {
                let fx = slot.pedal_mut(board)?;
                if fx.kind != Kind::Peq {
                    return Err("Expected a parametric EQ".into());
                }
                fx.voicing = config;
            }
            Self::ParameterPair {
                slot,
                parameter,
                values,
            } => {
                for (offset, value) in values.into_iter().enumerate() {
                    slot.adjust(board, parameter + offset, Change::Set(value))?;
                }
            }
            Self::AdjustParameter {
                slot,
                parameter,
                steps,
            } => slot.adjust(board, parameter, Change::Steps(steps))?,
            Self::Parameter {
                slot,
                parameter,
                change,
            } => slot.adjust(board, parameter, change)?,
            Self::Global(field, change) => field.change(board, change),
            Self::Route(field, change) => field.change(board, change),
            Self::Macro { control, delta } => control.change(board, delta)?,
            Self::LoadAsset {
                lane,
                target,
                kind,
                path,
            } => {
                let (trim, info) =
                    load_asset_with_info(board, lane, target, kind, path.canonicalize()?, rate)?;
                return Ok(Feedback::Loaded { kind, trim, info });
            }
            Self::Bind { target, number } => {
                target.assign(board, number)?;
                return Ok(Feedback::Bound(number));
            }
            Self::Unbind(target) => target.remove(board)?,
            Self::ClearBindings(slot) => slot.clear_bindings(board)?,
            Self::Expression {
                slot,
                parameter,
                end,
            } => {
                return Ok(Feedback::Expression(
                    slot.expression(board, parameter, end)?,
                ));
            }
            Self::Control { number, value } => {
                control(board, number, value);
            }
            Self::Scene(action) => {
                if let Some(number) = action.apply(board)? {
                    return Ok(Feedback::Bound(number));
                }
            }
        }
        Ok(Feedback::None)
    }
}

#[cfg(test)]
mod tests;
