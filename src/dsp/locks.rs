//! Monitor-only overrides. A single set of processors stays warm across rack
//! swaps, even when the new program contains no corresponding pedal.
use super::{db, Format, Frame, Kind, Parameters, Pedal, Preset, Rack, Result, Unit};
use crate::preset::{Parameter, INPUT_TRIM};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lock {
    Input,
    Gate,
    Transpose,
    Doubler,
}

impl Lock {
    pub const ALL: [Self; 4] = [Self::Input, Self::Gate, Self::Transpose, Self::Doubler];

    fn kind(self) -> Option<Kind> {
        match self {
            Self::Input => None,
            Self::Gate => Some(Kind::Gate),
            Self::Transpose => Some(Kind::Pitch),
            Self::Doubler => Some(Kind::Doubler),
        }
    }

    pub fn parameters(self) -> &'static [Parameter] {
        match self.kind() {
            None => &[INPUT_TRIM],
            Some(kind) => kind.parameters(),
        }
    }

    pub fn source(self, board: &Preset) -> [i16; 3] {
        let Some(kind) = self.kind() else {
            return [board.input_db, 0, 0];
        };
        let mut values = [0; 3];
        if let Some(p) = board.pedals().find(|p| p.kind == kind && p.enabled) {
            for (value, &source) in values.iter_mut().zip(&p.values) {
                *value = source;
            }
        } else {
            for (dst, spec) in values.iter_mut().zip(self.parameters()) {
                *dst = spec.default;
            }
            // Locking pitch on a board with no pitch pedal starts at unison.
            if self == Self::Transpose {
                values[0] = 0;
            }
        }
        values
    }
}

/// Slots are stored in Lock::ALL order. None follows the underlying preset.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Locks([Option<[i16; 3]>; 4]);

impl Locks {
    pub fn get(self, lock: Lock) -> Option<[i16; 3]> {
        self.0[lock as usize]
    }
    pub fn count(self) -> usize {
        self.0.iter().flatten().count()
    }
    pub fn set(&mut self, lock: Lock, values: Option<[i16; 3]>) -> Result<()> {
        if let Some(v) = values {
            if lock
                .parameters()
                .iter()
                .zip(v)
                .any(|(spec, value)| !spec.contains(value))
            {
                return Err("Global lock value out of range".into());
            }
        }
        self.0[lock as usize] = values;
        Ok(())
    }
    pub fn validate(mut self) -> Result<()> {
        for lock in Lock::ALL {
            self.set(lock, self.get(lock))?;
        }
        Ok(())
    }
    pub fn replaces(self, kind: Kind) -> bool {
        let key = match kind {
            Kind::Gate | Kind::CustomGate => Lock::Gate,
            Kind::Pitch => Lock::Transpose,
            Kind::Doubler => Lock::Doubler,
            _ => return false,
        };
        self.get(key).is_some()
    }
    pub(crate) fn parameters(self, preset: &Preset) -> Parameters {
        let mut state = Parameters::new(preset);
        if let Some([input, ..]) = self.get(Lock::Input) {
            state.input = db(input.into());
        }
        for (p, (on, _)) in preset.pedals().zip(&mut state.pedals) {
            if self.replaces(p.kind) {
                *on = false;
            }
        }
        state
    }
}

impl Rack {
    // A just-built rack has never been heard. Start at the held settings
    // instead of fading in from the underlying preset for one block.
    pub(crate) fn initialize_locks(&mut self, params: &Parameters) {
        self.apply(params);
        self.input = self.targets[0];
        for fx in self.paths.iter_mut().flatten() {
            fx.mix = u8::from(fx.on) as f32;
        }
    }
}

pub(crate) struct GlobalFx {
    gate: Unit,
    transpose: Unit,
    doubler: Unit,
}

impl GlobalFx {
    pub fn new(format: Format, locks: Locks) -> Result<Self> {
        let unit = |kind| Unit::prepare(&Pedal::new(kind), format);
        let mut fx = Self {
            gate: unit(Kind::Gate)?,
            transpose: unit(Kind::Pitch)?,
            doubler: unit(Kind::Doubler)?,
        };
        fx.update(locks, format.rate, true);
        Ok(fx)
    }
    pub fn update(&mut self, locks: Locks, rate: u32, initial: bool) {
        for (key, fx) in [
            (Lock::Gate, &mut self.gate),
            (Lock::Transpose, &mut self.transpose),
            (Lock::Doubler, &mut self.doubler),
        ] {
            let values = locks.get(key);
            if let Some(v) = values {
                fx.values[..3].copy_from_slice(&v.map(f32::from));
                if !fx.on {
                    fx.reset(rate);
                }
            }
            fx.on = values.is_some();
            if initial {
                fx.mix = u8::from(fx.on) as f32;
            }
        }
    }
    pub fn before(&mut self, rack: &mut Rack, data: &mut [Frame]) {
        let rate = rack.format.rate as f32;
        self.gate.run(data, &mut rack.tmp, data.len(), rate);
        self.transpose.run(data, &mut rack.tmp, data.len(), rate);
    }
    pub fn after(&mut self, rack: &mut Rack, data: &mut [Frame]) {
        self.doubler
            .run(data, &mut rack.tmp, data.len(), rack.format.rate as f32);
    }
}
