//! Read-only import of the factory patch section in local MP-300 updates.
//! No updater, hardware I/O, vendor DSP code or device writes.
use crate::{
    decode::{patch, u32_at},
    Options, Patch, Reason, Report, Status, Warning,
};
use rifflumen::{library, preset::Preset, Format, Rack, Result};
use std::{
    fs::{self, File},
    io::Read,
    path::Path,
};

const COUNT: usize = 99;
const RECORD: usize = 1024;
const LIMIT: usize = 20 * 1024 * 1024;
const COLLECTION: &str = "Ampero II Stomp";

/// Verify the model, version, section boundaries and each compressed record
/// before publishing any files.
pub fn decode_bank(file: &[u8]) -> Result<Vec<Patch>> {
    if !(124..=LIMIT).contains(&file.len())
        || &file[..4] != b"HTFW"
        || &file[12..19] != b"MP-300\0"
        || !matches!(&file[28..32], b"V\x02\x04\x00" | b"V\x02\x04\x01")
        || u32_at(file, 8) as usize != file.len()
        || u32_at(file, 100) as usize != COUNT * RECORD
    {
        return Err("Expected a complete Ampero II Stomp 2.4.0 or 2.4.1 firmware file".into());
    }
    let image = lzo::decompress(&file[124..], LIMIT)?;
    if image.len() != u32_at(file, 36) as usize {
        return Err("Bad firmware image length".into());
    }
    let start = u32_at(file, 96) as usize;
    let bank = image
        .get(start..)
        .and_then(|s| s.get(..COUNT * RECORD))
        .ok_or("Invalid factory section")?;
    bank.as_chunks::<RECORD>()
        .0
        .iter()
        .enumerate()
        .map(|(i, record)| {
            decode_record(&file[28..32], record).map_err(|e| format!("{}: {e}", address(i)).into())
        })
        .collect()
}

fn address(i: usize) -> String {
    format!("A{:02}-{}", i / 3, i % 3 + 1)
}

fn decode_record(version: &[u8], record: &[u8]) -> Result<Patch> {
    let size = u32_at(record, 4) as usize;
    let packed = record[20..].get(..size).ok_or("Invalid patch length")?;
    if crc32fast::hash(packed) != u32_at(record, 8) {
        return Err("Patch CRC mismatch".into());
    }
    let raw = lzo::decompress(packed, 8700)?;
    if raw.len() != 8700 {
        return Err("Bad patch size".into());
    }
    from_record(version, &raw)
}

// Firmware reserves 14 storage slots per scene. Editor exports use 12.
// Later scenes may contain sparse overrides with all-ones sentinels.
fn from_record(version: &[u8], raw: &[u8]) -> Result<Patch> {
    if raw[208..216] != [255; 8] || raw[7306] != 1 {
        return Err("Unrecognized factory patch layout".into());
    }
    let mut board = [0; 72];
    board[..12].copy_from_slice(&raw[131..143]);
    board[12..24].copy_from_slice(&raw[145..157]);
    board[24..].copy_from_slice(&raw[160..208]);
    let mut data = [0; 6399];
    data[6060..6085].copy_from_slice(&raw[7286..7311]);
    for scene in 0..5 {
        for slot in 0..12 {
            let storage = scene * 14 + slot;
            let dst = scene * 12 + slot;
            data[6000 + dst] = match raw[7216 + storage] {
                255 if scene > 0 => raw[7216 + slot],
                value => value,
            };
            for p in (0..100).step_by(4) {
                let offset = 216 + storage * 100 + p;
                let source = if scene > 0 && u32_at(raw, offset) == u32::MAX {
                    216 + slot * 100 + p
                } else {
                    offset
                };
                data[dst * 100 + p..dst * 100 + p + 4].copy_from_slice(&raw[source..source + 4]);
            }
        }
    }
    patch(version, &raw[..101], &board, &data, &raw[7312..7852])
}

// Measure a repeatable plucked reference across guitar and bass registers.
// The gain is static, so dynamics and drive levels remain under player control.
fn reference() -> Vec<f32> {
    use std::f32::consts::TAU;
    let mut signal = Vec::new();
    for hz in [82.41, 110., 146.83, 196., 246.94, 329.63, 55., 164.81] {
        for i in 0..12000 {
            let t = i as f32 / 48000.;
            let phase = TAU * t * hz;
            let pick = (t * 1800.).min(1.) * (-12. * t).exp();
            let tone = phase.sin()
                + 0.5 * (2. * phase).sin()
                + 0.28 * (3. * phase).sin()
                + 0.16 * (7. * phase).sin();
            signal.push(0.175 * tone * pick);
        }
    }
    signal
}

fn balance(preset: &mut Preset, signal: &[f32], warnings: &mut Vec<Warning>) -> Result<()> {
    let mut rack = Rack::prepare(
        preset,
        Format {
            rate: 48000,
            size: 128,
        },
    )?;
    let mut peak = 0_f32;
    let mut energy = 0_f64;
    for input in signal.as_chunks::<128>().0 {
        let mut block = input.map(|s| [s, s]);
        rack.process(&mut block);
        for sample in block.into_iter().flatten() {
            peak = peak.max(sample.abs());
            energy += f64::from(sample).powi(2);
        }
    }
    let rms = (energy / (signal.len() * 2) as f64).sqrt() as f32;
    if !rms.is_finite() || rms < 1e-7 {
        return Err(format!("Invalid or silent reference render for {}", preset.name).into());
    }
    let correction = (-21. - 20. * rms.log10())
        .min(-7. - 20. * peak.log10())
        .min(18.)
        .round() as i16;
    preset.level_db = (preset.level_db + correction).clamp(-48, 24);
    warnings.push(Warning::new(
        "LEVEL",
        Reason::Approximation,
        format!(
            "Factory playback trim on synthetic reference. Final level {:+} dB",
            preset.level_db
        ),
    ));
    Ok(())
}

/// Write a named subdirectory of a library, keeping reports outside the
/// preset scanner. Refuse an existing collection, even if it is incomplete.
pub fn import(input: &Path, root: &Path) -> Result<usize> {
    let mut image = Vec::new();
    File::open(input)?
        .take(LIMIT as u64 + 1)
        .read_to_end(&mut image)?;
    let patches = decode_bank(&image)?;
    let signal = reference();
    let mut entries = Vec::new();
    for (i, patch) in patches.iter().enumerate() {
        for scene in &patch.scenes {
            let mut warnings = vec![];
            let mut preset = patch.to_preset(
                &Options {
                    scene: scene.number,
                    ..Options::default()
                },
                &mut warnings,
            )?;
            // Every active scene is written individually in bank mode.
            warnings.retain(|w| w.reason != Reason::UnsupportedScene);
            if warnings
                .iter()
                .any(|w| matches!(w.reason, Reason::MissingAsset | Reason::UnsupportedBlock))
            {
                return Err(
                    format!("{} contains unmapped effects: {warnings:?}", address(i)).into(),
                );
            }
            let suffix = if scene.number == 1 {
                String::new()
            } else {
                format!(" S{}", scene.number)
            };
            preset.name = format!("{} {}{}", address(i), patch.name, suffix);
            // A00-1 already has the built-in STRIKE compensation.
            if i != 0 {
                balance(&mut preset, &signal, &mut warnings)?;
            }
            preset.validate()?;
            entries.push((i, scene.number, preset, warnings));
        }
    }
    let presets = root.join("presets").join(COLLECTION);
    let reports = root.join("reports").join(COLLECTION);
    if presets.try_exists()? || reports.try_exists()? {
        return Err(
            "Ampero II Stomp collection already exists. Choose a fresh output directory".into(),
        );
    }
    fs::create_dir_all(root.join("presets"))?;
    fs::create_dir_all(root.join("reports"))?;
    fs::create_dir(&reports)?;
    fs::create_dir(&presets)?;
    let count = entries.len();
    for (i, scene, preset, warnings) in entries {
        let filename = format!("{}.json", preset.name.replace(['/', '\\', ':'], "-"));
        let output = presets.join(&filename);
        library::save(&preset, &output, false)?;
        let status = if warnings.iter().all(|w| w.reason == Reason::Approximation) {
            Status::Success
        } else {
            Status::Partial
        };
        let report = Report {
            source: input.into(),
            scene,
            status,
            output: Some(output),
            warnings,
            patch: Some(patches[i].clone()),
            error: None,
        };
        serde_json::to_writer_pretty(File::create_new(reports.join(&filename))?, &report)?;
    }
    Ok(count)
}
