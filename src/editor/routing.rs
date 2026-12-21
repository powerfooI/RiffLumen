//! Controls for the split before A/B and the two returns before POST.
use super::{Change, Global};
use crate::preset::{Parameter, Preset, BLEND, CROSSOVER, RETURN_DELAY, RETURN_LEVEL, RETURN_PAN};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Bus {
    A,
    B,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RouteControl {
    Shared,
    Crossover,
    Blend,
    Level(Bus),
    Pan(Bus),
    Delay(Bus),
    Phase(Bus),
}

impl RouteControl {
    pub const ALL: [Self; 11] = [
        Self::Shared,
        Self::Crossover,
        Self::Blend,
        Self::Level(Bus::A),
        Self::Pan(Bus::A),
        Self::Delay(Bus::A),
        Self::Phase(Bus::A),
        Self::Level(Bus::B),
        Self::Pan(Bus::B),
        Self::Delay(Bus::B),
        Self::Phase(Bus::B),
    ];

    pub fn spec(self, board: &Preset) -> Parameter {
        match self {
            Self::Shared => Parameter {
                name: "Shared",
                unit: "",
                min: 0,
                max: board.lanes[0].len() as i16,
                default: 0,
                step: 1,
            },
            Self::Crossover => CROSSOVER,
            Self::Blend => BLEND,
            Self::Level(_) => RETURN_LEVEL,
            Self::Pan(_) => RETURN_PAN,
            Self::Delay(_) => RETURN_DELAY,
            Self::Phase(_) => Parameter {
                name: "Phase",
                unit: "",
                min: 0,
                max: 1,
                default: 0,
                step: 1,
            },
        }
    }

    pub fn value(self, board: &Preset) -> i16 {
        let branches = &board.routing.branches;
        match self {
            Self::Shared => board.shared_slots() as i16,
            Self::Crossover => board.routing.hz as i16,
            Self::Blend => board.blend.into(),
            Self::Level(bus) => branches[bus as usize].db,
            Self::Pan(bus) => branches[bus as usize].pan,
            Self::Delay(bus) => branches[bus as usize].delay as i16,
            Self::Phase(bus) => branches[bus as usize].invert.into(),
        }
    }

    pub fn bus(self) -> Option<Bus> {
        match self {
            Self::Level(b) | Self::Pan(b) | Self::Delay(b) | Self::Phase(b) => Some(b),
            _ => None,
        }
    }

    pub(super) fn change(self, board: &mut Preset, change: Change) {
        use RouteControl::*;
        if matches!(change, Change::Steps(0)) {
            return;
        }
        match self {
            Shared => {
                let count = board.shared_slots() as i16;
                let value = match change {
                    Change::Steps(n) => count.saturating_add(n),
                    Change::Set(n) => n,
                    Change::Reset => 0,
                };
                board.routing.prefix = value.clamp(0, board.lanes[0].len() as i16) as u8;
            }
            Crossover => {
                let hz = board.routing.hz as i16;
                // Zero is full range. Increasing from full range starts at 800 Hz.
                board.routing.hz = match change {
                    Change::Reset | Change::Set(0) => 0,
                    Change::Steps(n) if n < 0 && hz <= CROSSOVER.min => 0,
                    Change::Steps(_) if hz == 0 => CROSSOVER.default,
                    _ => change.value(
                        hz,
                        crate::preset::Parameter {
                            step: if hz <= 200 { 10 } else { 50 },
                            ..CROSSOVER
                        },
                    ),
                } as u16;
            }
            Blend => Global::Blend.change(board, change),
            Level(bus) => {
                let b = &mut board.routing.branches[bus as usize];
                b.db = change.value(b.db, RETURN_LEVEL);
            }
            Pan(bus) => {
                let b = &mut board.routing.branches[bus as usize];
                b.pan = change.value(b.pan, RETURN_PAN);
            }
            Delay(bus) => {
                let b = &mut board.routing.branches[bus as usize];
                b.delay = change.value(b.delay as i16, RETURN_DELAY) as u16;
            }
            Phase(bus) => {
                let b = &mut board.routing.branches[bus as usize];
                b.invert = match change {
                    Change::Steps(_) => !b.invert,
                    Change::Set(value) => value != 0,
                    Change::Reset => false,
                }
            }
        }
    }
}
