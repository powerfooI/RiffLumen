//! Render into a private staging directory next to the take. The desktop can
//! publish the synchronized files as one version or drop them on cancellation.
use super::{wet_path, Sources};
use crate::{
    dsp::locks::{GlobalFx, Lock, Locks},
    practice::record::{space, writer},
    preset::Preset,
    Format, Rack, Result,
};
use std::path::{Path, PathBuf};

pub struct Version {
    _stage: tempfile::TempDir,
    pub dry: PathBuf,
    /// Excludes padding added to the dry and guide files for the effects tail.
    pub performance_frames: u32,
    pub peak: f32,
}

/// Render at the source rate, with global locks but no monitor gain or limiter.
/// Returning false from the progress callback discards the unpublished files.
pub fn reamp(
    dry: &Path,
    performance_frames: Option<u32>,
    board: &Preset,
    locks: Locks,
    size: usize,
    mut progress: impl FnMut(u8) -> bool,
) -> Result<Version> {
    if dry.with_extension("recording").try_exists()? {
        return Err("Finish recording before reamping".into());
    }
    let mut input = Sources::new(dry)?;
    let frames = performance_frames.unwrap_or(input.len);
    if frames == 0 || frames > input.len {
        return Err(crate::Diagnostic::DamagedRecording.into());
    }
    let rate = input.rate;
    let format = Format { rate, size };
    let mut rack = Rack::prepare(board, format)?;
    rack.initialize_locks(&locks.parameters(board));
    let mut globals = GlobalFx::new(format, locks)?;
    let mut tail = rack.tail();
    for lock in [Lock::Transpose, Lock::Doubler] {
        if locks.get(lock).is_some() {
            tail += rate as usize / 10;
        }
    }
    let total = frames as usize + tail;
    let dir = dry.parent().ok_or("Missing take folder")?;
    let layered = input.layers.is_some();
    space::check(dir, rate, layered, total)?;
    let stage = tempfile::tempdir_in(dir)?;
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)?
        .as_millis();
    let path = stage.path().join(format!("{stamp}-reamp-dry.wav"));
    let mut di = writer(&path, rate, 1)?;
    let mut wet = writer(&wet_path(&path)?, rate, 2)?;
    let mut guides = layered
        .then(|| writer(&path.with_extension("rlback"), rate, 3))
        .transpose()?;
    let mut block = vec![[0.; 2]; size];
    let mut peak = 0_f32;
    for offset in (0..total).step_by(size) {
        if offset % (size * 16) == 0 && !progress((offset as u64 * 100 / total as u64) as u8) {
            return Err("Render cancelled".into());
        }
        if offset % (rate as usize) < size {
            space::check(dir, rate, layered, total)?;
        }
        let count = size.min(total - offset);
        let valid = size.min((frames as usize).saturating_sub(offset));
        block.fill([0.; 2]);
        for (i, frame) in block[..count].iter_mut().enumerate() {
            let [d, _, _, a, b, c] = if i < valid {
                input.next(true)?
            } else {
                [0.; 6]
            };
            *frame = [d; 2];
            di.write_sample(d)?;
            if let Some(aux) = guides.as_mut() {
                for sample in [a, b, c] {
                    aux.write_sample(sample)?;
                }
            }
        }
        globals.before(&mut rack, &mut block);
        rack.process_valid(&mut block, valid);
        globals.after(&mut rack, &mut block);
        for &sample in block[..count].iter().flatten() {
            if !sample.is_finite() {
                return Err("Non-finite model output".into());
            }
            peak = peak.max(sample.abs());
            wet.write_sample(sample)?;
        }
    }
    di.finalize()?;
    wet.finalize()?;
    if let Some(aux) = guides {
        aux.finalize()?;
    }
    Ok(Version {
        _stage: stage,
        dry: path,
        performance_frames: frames,
        peak,
    })
}
