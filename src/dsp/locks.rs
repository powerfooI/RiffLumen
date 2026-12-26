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

/// Four gain controls in dB. Shelves at the extremes, bells in the middle.
pub const COMPENSATION_HZ: [u16; 4] = [120, 400, 1600, 5000];
pub const COMPENSATION_LIMIT: i16 = 12;
type Slots = [Option<[i16; 3]>; 4];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "StoredLocks", into = "StoredLocks")]
pub struct Locks {
    slots: Slots,
    eq: [i16; 4],
}

// A flat correction keeps the original v1 session representation.
#[derive(Serialize, Deserialize)]
#[serde(untagged)]
enum StoredLocks {
    Original(Slots),
    Corrected { slots: Slots, eq: [i16; 4] },
}

impl From<StoredLocks> for Locks {
    fn from(value: StoredLocks) -> Self {
        match value {
            StoredLocks::Original(slots) => Self { slots, eq: [0; 4] },
            StoredLocks::Corrected { slots, eq } => Self { slots, eq },
        }
    }
}

impl From<Locks> for StoredLocks {
    fn from(value: Locks) -> Self {
        if value.eq == [0; 4] {
            Self::Original(value.slots)
        } else {
            Self::Corrected {
                slots: value.slots,
                eq: value.eq,
            }
        }
    }
}

impl Locks {
    pub fn compensation(self) -> [i16; 4] {
        self.eq
    }
    pub fn set_compensation(&mut self, gains: [i16; 4]) -> Result<()> {
        if !gains
            .iter()
            .all(|g| (-COMPENSATION_LIMIT..=COMPENSATION_LIMIT).contains(g))
        {
            return Err("Instrument EQ gain out of range".into());
        }
        self.eq = gains;
        Ok(())
    }

    pub fn get(self, lock: Lock) -> Option<[i16; 3]> {
        self.slots[lock as usize]
    }
    pub fn count(self) -> usize {
        self.slots.iter().flatten().count()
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
        self.slots[lock as usize] = values;
        Ok(())
    }
    pub fn validate(mut self) -> Result<()> {
        self.set_compensation(self.eq)?;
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
            fx.motion = super::automation::Motion::new(fx.values);
        }
    }
}

pub(crate) struct GlobalFx {
    correction: super::peq::Processor,
    gains: [i16; 4],
    was_corrected: bool,
    gate: Unit,
    transpose: Unit,
    doubler: Unit,
}

impl GlobalFx {
    pub fn new(format: Format, locks: Locks) -> Result<Self> {
        let unit = |kind| Unit::prepare(&Pedal::new(kind), format);
        let mut fx = Self {
            correction: Default::default(),
            gains: [0; 4],
            // Prime the flat filter once so the first live edit fades in.
            was_corrected: true,
            gate: unit(Kind::Gate)?,
            transpose: unit(Kind::Pitch)?,
            doubler: unit(Kind::Doubler)?,
        };
        use super::peq::Shape::*;
        fx.correction.voicing.bands = [LowShelf, Bell, Bell, HighShelf];
        fx.update(locks, format.rate, true);
        Ok(fx)
    }
    pub fn update(&mut self, locks: Locks, rate: u32, initial: bool) {
        self.gains = locks.compensation();
        for (key, fx) in [
            (Lock::Gate, &mut self.gate),
            (Lock::Transpose, &mut self.transpose),
            (Lock::Doubler, &mut self.doubler),
        ] {
            let values = locks.get(key);
            if let Some(v) = values {
                let mut values = fx.values;
                values[..3].copy_from_slice(&v.map(f32::from));
                fx.update(values, rate);
                if initial || !fx.on {
                    fx.reset(rate);
                }
            }
            fx.on = values.is_some();
            if initial {
                fx.mix = u8::from(fx.on) as f32;
                fx.motion = super::automation::Motion::new(fx.values);
            }
        }
    }
    pub fn before(&mut self, rack: &mut Rack, data: &mut [Frame]) {
        let rate = rack.format.rate as f32;
        // Keep a dry block as the transition endpoint when returning to flat.
        // The PEQ crossfades changed sections and caches their coefficients.
        let enabled = self.gains != [0; 4];
        if enabled || self.was_corrected {
            let [a, b, c, d] = COMPENSATION_HZ.map(f32::from);
            let [low, body, bite, air] = self.gains.map(f32::from);
            self.correction.run(
                data,
                rate,
                &[
                    a, low, 7., b, body, 10., c, bite, 10., d, air, 7., 19., 20001.,
                ],
            );
            self.was_corrected = enabled;
        }
        self.gate.run(data, &mut rack.tmp, data.len(), rate);
        self.transpose.run(data, &mut rack.tmp, data.len(), rate);
    }
    pub fn after(&mut self, rack: &mut Rack, data: &mut [Frame]) {
        self.doubler
            .run(data, &mut rack.tmp, data.len(), rack.format.rate as f32);
    }
}
