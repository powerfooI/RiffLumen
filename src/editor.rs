//! Frontend-independent high-level controls. Read directly from the graph so
//! pedal edits, preset recalls, MIDI and the four performance dials agree.
use crate::{
    preset::{Kind, Pedal, Preset, MAX_PEDALS},
    Result,
};
use std::path::PathBuf;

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

/// Explicit indices address individual captures in a stacked model chain.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum AssetTarget {
    /// Replace the first suitable pedal, or place a new one next to the amp.
    #[default]
    Auto,
    Insert(usize),
    Replace(usize),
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
    let target = match target {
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
    };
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

    /// Insert before the indicated pedal, or append at the end of the path.
    pub fn insert(self, board: &mut Preset, pedal: Pedal) -> Result<()> {
        if board.pedals().count() >= MAX_PEDALS {
            return Err("Effect chain full".into());
        }
        self.check_gap(board)?;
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
