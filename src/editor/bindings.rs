//! Apply pedal bindings independently of the MIDI driver.
use super::Slot;
use crate::{preset::Preset, Diagnostic, Result};

/// The fourth slot maps bypass (0–63 off, 64–127 on). Multiple pedals can
/// deliberately share one controller. Bindings move with their pedal.
pub fn control(board: &mut Preset, number: u8, value: u8) -> bool {
    let mut changed = false;
    for fx in board.lanes.iter_mut().flatten() {
        for (i, p) in fx.kind.parameters().iter().enumerate() {
            if fx.cc(i) == Some(number) {
                let [heel, toe] = fx.expression[i].unwrap_or([p.min, p.max]);
                // Interpolate in native units. Endpoints can run in either direction.
                let span = i32::from(toe) - i32::from(heel);
                let delta = (span.abs() * i32::from(value.min(127)) + 63) / 127;
                let v = (i32::from(heel) + span.signum() * delta) as i16;
                changed |= v != fx.values[i];
                fx.set(i, v);
            }
        }
        if fx.midi[3] == Some(number) {
            changed |= fx.enabled != (value >= 64);
            fx.enabled = value >= 64;
        }
    }
    changed
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Binding {
    Scene(usize),
    Switch(Slot),
    Parameter { slot: Slot, parameter: usize },
}

#[derive(Debug, Clone, Copy)]
pub enum ExpressionEnd {
    Heel,
    Toe,
}

impl Binding {
    pub fn number(self, board: &Preset) -> Option<u8> {
        match self {
            Self::Scene(i) => board.scene_cc.get(i).copied().flatten(),
            Self::Switch(slot) => slot.pedal(board)?.midi[3],
            Self::Parameter { slot, parameter } => slot.pedal(board)?.cc(parameter),
        }
    }

    pub(super) fn remove(self, board: &mut Preset) -> Result<()> {
        match self {
            Self::Scene(i) => {
                super::SceneEdit::Unbind(i).apply(board)?;
            }
            Self::Switch(slot) => slot.pedal_mut(board)?.midi[3] = None,
            Self::Parameter { slot, parameter } => {
                let fx = slot.pedal_mut(board)?;
                fx.kind
                    .parameters()
                    .get(parameter)
                    .ok_or("Invalid parameter")?;
                if parameter < 3 {
                    fx.midi[parameter] = None;
                } else {
                    fx.extra_midi[parameter - 3] = None;
                }
                fx.expression[parameter] = None;
            }
        }
        Ok(())
    }

    pub(super) fn assign(self, board: &mut Preset, number: u8) -> Result<()> {
        // Pedals may share a CC, but a scene has exclusive use of its switch.
        match self {
            Self::Scene(i) => {
                super::scenes::require(board, i)?;
                if !board.scene_cc_available(i, number) {
                    return Err(Diagnostic::ControllerConflict.into());
                }
                board.scene_cc[i] = Some(number);
            }
            _ if number >= 120 || board.scene_cc.contains(&Some(number)) => {
                return Err(Diagnostic::ControllerConflict.into());
            }
            Self::Parameter { slot, parameter } => {
                let fx = slot.pedal_mut(board)?;
                fx.kind
                    .parameters()
                    .get(parameter)
                    .ok_or("Invalid parameter")?;
                fx.bind(parameter, number);
            }
            Self::Switch(slot) => slot.pedal_mut(board)?.midi[3] = Some(number),
        }
        Ok(())
    }
}

impl Slot {
    pub(super) fn clear_bindings(self, board: &mut Preset) -> Result<()> {
        let fx = self.pedal_mut(board)?;
        fx.midi.fill(None);
        fx.extra_midi.fill(None);
        fx.expression.fill(None);
        Ok(())
    }

    pub(super) fn expression(
        self,
        board: &mut Preset,
        parameter: usize,
        end: ExpressionEnd,
    ) -> Result<[i16; 2]> {
        let fx = self.pedal_mut(board)?;
        let spec = fx
            .kind
            .parameters()
            .get(parameter)
            .ok_or("Invalid parameter")?;
        if fx.cc(parameter).is_none() {
            return Err(Diagnostic::BindingRequired.into());
        }
        let value = *fx.values.get(parameter).ok_or("Missing parameter")?;
        let ends = fx.expression[parameter].get_or_insert([spec.min, spec.max]);
        ends[end as usize] = value;
        Ok(*ends)
    }
}
