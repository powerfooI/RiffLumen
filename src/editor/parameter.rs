//! Shared control metadata and stepping for all signal paths.
use super::Slot;
use crate::{
    preset::{Parameter, Preset, BLEND, INPUT_TRIM, OUTPUT_LEVEL},
    Result,
};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Global {
    Input,
    Level,
    Blend,
}

impl Global {
    pub const ALL: [Self; 3] = [Self::Input, Self::Level, Self::Blend];

    pub fn spec(self) -> Parameter {
        match self {
            Self::Input => INPUT_TRIM,
            Self::Level => OUTPUT_LEVEL,
            Self::Blend => BLEND,
        }
    }

    pub fn value(self, board: &Preset) -> i16 {
        match self {
            Self::Input => board.input_db,
            Self::Level => board.level_db,
            Self::Blend => board.blend.into(),
        }
    }

    pub(super) fn change(self, board: &mut Preset, change: Change) {
        let value = change.value(self.value(board), self.spec());
        match self {
            Self::Input => board.input_db = value,
            Self::Level => board.level_db = value,
            Self::Blend => board.blend = value as u8,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub enum Change {
    Steps(i16),
    Set(i16),
    Reset,
}

impl Change {
    pub(super) fn value(self, current: i16, spec: Parameter) -> i16 {
        let value = match self {
            Self::Steps(n) => i32::from(current) + i32::from(n) * i32::from(spec.step),
            Self::Set(v) => v.into(),
            Self::Reset => spec.default.into(),
        };
        value.clamp(spec.min.into(), spec.max.into()) as i16
    }
}

impl Slot {
    pub(super) fn adjust(self, board: &mut Preset, parameter: usize, steps: i16) -> Result<()> {
        let fx = self.pedal_mut(board)?;
        let spec = *fx
            .kind
            .parameters()
            .get(parameter)
            .ok_or("Invalid parameter")?;
        let value = fx.values.get_mut(parameter).ok_or("Missing parameter")?;
        *value = Change::Steps(steps).value(*value, spec);
        Ok(())
    }
}
