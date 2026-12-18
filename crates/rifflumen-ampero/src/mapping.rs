use crate::{decode::SLOTS, Asset, Block, Options, Patch, Routing, Scene};
use rifflumen::{
    editor::{load_asset, AssetTarget},
    preset::{Kind, Pedal, Preset},
    Format, Rack, Result,
};
use serde::Serialize;

#[derive(Debug, Serialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum Reason {
    Approximation,
    UnsupportedBlock,
    UnsupportedScene,
    UnsupportedSetting,
    MissingAsset,
    OutOfRange,
}

#[derive(Debug, Serialize)]
pub struct Warning {
    pub slot: &'static str,
    pub reason: Reason,
    pub message: String,
}

impl Warning {
    pub(crate) fn new(slot: &'static str, reason: Reason, message: impl Into<String>) -> Self {
        Self {
            slot,
            reason,
            message: message.into(),
        }
    }
}

fn native(block: &Block, tempo: u16, warnings: &mut Vec<Warning>) -> Option<Pedal> {
    use Kind::*;
    use Reason::*;
    let p = &block.parameters;
    let slot = block.slot;
    let mut warn = |reason, message| warnings.push(Warning::new(slot, reason, message));
    // Entries are source parameter indices in native control order.
    let (kind, order): (Kind, &[usize]) = match block.id {
        0x0000001d => {
            if p[3] != 0. {
                warn(
                    UnsupportedSetting,
                    "External side chain replaced by internal detection",
                );
            }
            (CustomGate, &[0, 1, 2])
        }
        0x05000005 => (MagicWah, &[0, 1, 2, 3]),
        0x03000000 => (GreenDrive, &[0, 1, 2]),
        0x07000035 => (Brit2204, &[0, 1, 2, 3, 4, 5]),
        0x09000017 => {
            if p[0] != 4. || p[1] != 0. {
                warn(
                    UnsupportedSetting,
                    "V30 has a fixed microphone and position",
                );
            }
            (V30, &[2, 3, 4])
        }
        0x06000003 => (Volume, &[0]),
        0x0b000022 => {
            if (p[1], p[4], p[10], p[11]) != (4., 8., 1., 1.) {
                warn(
                    UnsupportedSetting,
                    "Delay times replaced by quarter and dotted eighth notes at scene tempo",
                );
            }
            if p[12] != 0. {
                warn(UnsupportedSetting, "Delay trail switch unavailable");
            }
            (DualDelay, &[TEMPO, 2, 0, 5, 3, 6, 7, 8, 9])
        }
        0x0c00000d => {
            if p[6] != 0. {
                warn(UnsupportedSetting, "Reverb trail switch unavailable");
            }
            (Concert, &[1, 2, 0, 3, 4, 5])
        }
        0x0a100000..=0x0a100031 => {
            warn(
                MissingAsset,
                "User IR omitted. Supply a local .wav with --ir",
            );
            return None;
        }
        0x0f000000..=0x0f00001d => {
            warn(
                MissingAsset,
                "Sound Clone omitted. Supply a replacement .nam with --nam",
            );
            return None;
        }
        id => {
            warnings.push(Warning::new(
                slot,
                UnsupportedBlock,
                format!("Unknown algorithm {id:#010x} omitted"),
            ));
            return None;
        }
    };
    warnings.push(Warning::new(
        slot,
        Approximation,
        format!(
            "{:#010x} → {} (native DSP and control curves)",
            block.id,
            kind.name()
        ),
    ));
    let mut pedal = Pedal::new(kind);
    for (i, (&source, control)) in order.iter().zip(kind.parameters()).enumerate() {
        let value = if source == TEMPO {
            f32::from(tempo)
        } else {
            p[source]
        };
        pedal.set(i, value.round() as i16);
        if value < f32::from(control.min) || value > f32::from(control.max) {
            warnings.push(Warning::new(
                slot,
                OutOfRange,
                format!(
                    "{} clamped from {value} to {}",
                    control.name, pedal.values[i]
                ),
            ));
        }
    }
    Some(pedal)
}

const TEMPO: usize = 25;

// Paths come exclusively from the caller. The editor file cannot request
// arbitrary local files. Use the player's IR trim and check the model offline.
fn replacement(asset: &Asset) -> Result<Pedal> {
    let path = &asset.path;
    let ext = if asset.kind == Kind::Ir { "wav" } else { "nam" };
    let meta = path.symlink_metadata()?;
    if !meta.is_file()
        || meta.len() > 64 * 1024 * 1024
        || !path
            .extension()
            .is_some_and(|s| s.eq_ignore_ascii_case(ext))
    {
        return Err(format!("Expected a regular .{ext} file up to 64 MiB").into());
    }
    let mut p = Preset::empty("Asset");
    load_asset(
        &mut p,
        0,
        AssetTarget::Insert(0),
        asset.kind,
        path.canonicalize()?,
        48000,
    )?;
    Rack::prepare(
        &p,
        Format {
            rate: 48000,
            size: 128,
        },
    )?;
    Ok(p.lanes[0].remove(0))
}

pub(crate) fn map(patch: &Patch, options: &Options, warnings: &mut Vec<Warning>) -> Result<Preset> {
    use Reason::*;
    let scene = patch
        .scenes
        .iter()
        .find(|s| s.number == options.scene)
        .ok_or_else(|| format!("Scene {} is unavailable", options.scene))?;
    for other in &patch.scenes {
        if other.number != scene.number {
            warnings.push(Warning::new(
                "SCENE",
                UnsupportedScene,
                format!(
                    "Scene {} retained in report only. Use --scene {} for a separate preset",
                    other.number, other.number
                ),
            ));
        }
    }
    for (i, asset) in options.assets.iter().enumerate() {
        if !asset.kind.needs_file()
            || !scene.blocks.iter().any(|b| b.slot == asset.slot)
            || options.assets[..i].iter().any(|a| a.slot == asset.slot)
        {
            return Err(format!("Invalid, empty or duplicate asset slot {}", asset.slot).into());
        }
    }
    let mut preset = Preset::empty(&patch.name);
    match patch.routing {
        Routing::Serial => (),
        Routing::Parallel => warnings.push(Warning::new(
            "A/B",
            Approximation,
            "Parallel lanes share the same input and a 50/50 mix. Hardware pan is not reproduced",
        )),
        Routing::SplitMix { .. } => warnings.push(Warning::new(
            "A/B",
            Approximation,
            "Shared prefix copied to both lanes. Split filters and mixer tapers are approximate",
        )),
    }
    for block in &scene.blocks {
        let mut pedal = None;
        if let Some(asset) = options.assets.iter().find(|a| a.slot == block.slot) {
            match replacement(asset) {
                Ok(fx) => {
                    warnings.push(Warning::new(
                        block.slot,
                        Approximation,
                        format!(
                            "Replaced {:#010x} with local {}. Original controls do not transfer",
                            block.id,
                            asset.kind.name()
                        ),
                    ));
                    pedal = Some(fx);
                }
                Err(e) => warnings.push(Warning::new(
                    block.slot,
                    MissingAsset,
                    format!(
                        "Cannot use {} ({e}). Trying native mapping",
                        asset.path.display()
                    ),
                )),
            }
        }
        let mut effects = if let Some(fx) = pedal {
            vec![fx]
        } else if let Some(effects) = crate::voices::translate(block, scene.tempo, warnings) {
            effects
        } else if let Some(fx) = native(block, scene.tempo, warnings) {
            vec![fx]
        } else {
            continue;
        };
        for fx in &mut effects {
            fx.enabled = block.enabled;
        }
        let pos = SLOTS
            .iter()
            .position(|&s| s == block.slot)
            .ok_or("Invalid source slot")?;
        let lane = match patch.routing {
            Routing::Serial => {
                if pos < 6 {
                    0
                } else {
                    2
                }
            }
            Routing::Parallel => pos / 6,
            Routing::SplitMix { split, merge } => {
                if pos < split {
                    // No native PRE bus. Both paths need the shared prefix.
                    preset.lanes[1].extend_from_slice(&effects);
                }
                if pos >= 6 {
                    1
                } else if pos >= merge {
                    2
                } else {
                    0
                }
            }
        };
        preset.lanes[lane].extend(effects);
    }
    if preset.pedals().next().is_none() {
        return Err("No supported effects in this scene".into());
    }
    if let Some(mixer) = &patch.mixer {
        let [a, b] = mixer.levels;
        let balance = mixer.balance.unwrap_or(50.);
        let weights = [a * (100. - balance), b * balance];
        if weights[0] + weights[1] > 0. {
            preset.blend = (100. * weights[1] / (weights[0] + weights[1])).round() as u8;
        }
        for (lane, pan) in mixer.pans.iter().enumerate() {
            if *pan != 0. {
                preset.lanes[lane].push(Pedal::new(Kind::Pan).with(&[(pan * 2.).round() as i16]));
            }
        }
    }
    apply_level(&mut preset, scene, &patch.routing, warnings);
    preset.validate()?;
    Ok(preset)
}

fn apply_level(preset: &mut Preset, scene: &Scene, routing: &Routing, warnings: &mut Vec<Warning>) {
    use Kind::*;
    use Reason::*;
    // Treat 50 as unity, before STRIKE's native compensation.
    let level = scene.level.clamp(1, 100);
    preset.level_db = if scene.level == 0 {
        -48
    } else {
        (20. * (f32::from(level) / 50.).log10()).round() as i16
    };
    if scene.level > 0
        && scene.blocks.len() == 8
        && *routing == Routing::Serial
        && preset.lanes[0]
            .iter()
            .map(|p| p.kind)
            .eq([CustomGate, MagicWah, GreenDrive, Brit2204, V30, Volume])
        && preset.lanes[2]
            .iter()
            .map(|p| p.kind)
            .eq([DualDelay, Concert])
    {
        preset.level_db += 3;
    }
    if scene.level > 100 || scene.level == 0 {
        warnings.push(Warning::new(
            "LEVEL",
            OutOfRange,
            format!("Level {} limited to {} dB", scene.level, preset.level_db),
        ));
    }
    warnings.push(Warning::new("LEVEL", Approximation,
        format!("Estimated patch gain {:+} dB. Hardware I/O and controller assignments are not reproduced", preset.level_db)));
}
