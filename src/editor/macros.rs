//! Map the performance knobs to the active graph.
use super::Slot;
use crate::{
    preset::{Kind, Pedal, Preset, MAX_PEDALS},
    Result,
};

#[derive(Debug, Copy, Clone)]
pub enum Macro {
    Drive,
    Tone,
    Space,
}
impl Macro {
    fn locate(self, p: &Preset) -> Option<(usize, usize, usize)> {
        let lanes = if matches!(self, Self::Space) {
            [2, 0, 1]
        } else {
            [0, 2, 1]
        };
        for l in lanes {
            for (i, fx) in p.lanes[l].iter().enumerate() {
                let knob = match self {
                    Self::Drive if fx.kind.is_head() || fx.kind == Kind::Gain => 0,
                    Self::Tone if fx.kind == Kind::Tilt => 0,
                    Self::Tone if fx.kind == Kind::GreenDrive => 1,
                    Self::Tone if fx.kind == Kind::Stack => 5,
                    Self::Space if fx.kind == Kind::Echo => 0,
                    Self::Space
                        if matches!(
                            fx.kind,
                            Kind::Tape
                                | Kind::Delay
                                | Kind::Reverb
                                | Kind::DualDelay
                                | Kind::StereoDelay
                                | Kind::Concert
                        ) =>
                    {
                        2
                    }
                    _ => continue,
                };
                return Some((l, i, knob));
            }
        }
        None
    }
    pub fn read(self, p: &Preset) -> (i16, bool) {
        self.locate(p)
            .map(|(l, i, k)| {
                let fx = &p.lanes[l][i];
                (fx.values[k], fx.enabled)
            })
            .unwrap_or(match self {
                Self::Drive => (0, false),
                Self::Tone => (50, false),
                Self::Space => (0, false),
            })
    }
    /// When a user removed a target pedal, turning its dial inserts it again.
    pub fn change(self, p: &mut Preset, delta: Option<i16>) -> Result<()> {
        let (l, i, k) = if let Some(pos) = self.locate(p) {
            pos
        } else {
            if p.pedals().count() >= MAX_PEDALS {
                return Err("Effect chain full".into());
            }
            let (l, kind) = match self {
                Self::Drive => (0, Kind::Gain),
                Self::Tone => (0, Kind::Tilt),
                Self::Space => (2, Kind::Echo),
            };
            let mut fx = Pedal::new(kind);
            fx.enabled = false;
            if delta.is_some() && kind == Kind::Echo {
                fx.values[0] = 0;
            }
            let index = if kind == Kind::Gain {
                0
            } else {
                p.lanes[l].len()
            };
            Slot { lane: l, index }.insert(p, fx)?;
            self.locate(p).unwrap()
        };
        let linked = if matches!(self, Self::Space) {
            linked_reverb(p, l, i)
        } else {
            None
        };
        let fx = &mut p.lanes[l][i];
        if let Some(step) = delta {
            fx.set(k, fx.values[k].saturating_add(step));
            fx.enabled = !matches!(self, Self::Space) || fx.values[k] > 0;
        } else {
            fx.enabled = !fx.enabled;
            if matches!(self, Self::Space) && fx.enabled && fx.values[k] == 0 {
                fx.values[k] = fx.kind.parameters()[k].default;
            }
        }
        if let Some(index) = linked {
            let (on, mix) = (fx.enabled, fx.values[k]);
            let room = &mut p.lanes[l][index];
            room.enabled = on;
            if delta.is_some() || room.values[2] == 0 {
                let amount = if room.kind == Kind::Concert {
                    (mix * 18 + 6) / 13
                } else {
                    mix * 9 / 10
                };
                room.set(2, amount);
            }
        }
        Ok(())
    }
}

fn linked_reverb(p: &Preset, l: usize, i: usize) -> Option<usize> {
    let target = match p.lanes[l][i].kind {
        Kind::DualDelay => Kind::Concert,
        Kind::Tape if p.pedals().any(|fx| fx.kind == Kind::Strike) => Kind::Reverb,
        _ => return None,
    };
    p.lanes[l]
        .iter()
        .enumerate()
        .skip(i + 1)
        .find(|(_, fx)| fx.kind == target)
        .map(|(j, _)| j)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Dials {
    pub drive: i16,
    pub drive_percent: bool,
    pub drive_off: bool,
    pub tone: i16,
    pub tone_off: bool,
    pub level: i16,
    pub echo: bool,
    pub linked_space: bool,
    pub external: bool,
}
impl Dials {
    pub fn read(p: &Preset) -> Self {
        let (drive, d) = Macro::Drive.read(p);
        let (tone, t) = Macro::Tone.read(p);
        let (level, echo) = Macro::Space.read(p);
        let head = Macro::Drive.locate(p).map(|(l, i, _)| p.lanes[l][i].kind);
        Self {
            drive,
            drive_percent: matches!(head, Some(Kind::Brit2204 | Kind::Stack)),
            drive_off: !d,
            tone,
            tone_off: !t,
            level,
            echo,
            linked_space: Macro::Space
                .locate(p)
                .is_some_and(|(l, i, _)| linked_reverb(p, l, i).is_some()),
            external: !matches!(
                head,
                Some(Kind::Crunch | Kind::Strike | Kind::Brit2204 | Kind::Stack)
            ),
        }
    }
}
