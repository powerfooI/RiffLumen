//! Offline tone matching. The original and the candidate each run through
//! the complete rack. Only the lightweight EQ search uses a predicted response.
mod analysis;
use analysis::Spectrum;
pub use analysis::{align, bands, power, power_db, score, BANDS};

use crate::{
    dsp::{locks::Locks, peq::Response},
    practice::loudness,
    preset::{Kind, Pedal, PedalScene, Preset, MAX_PEDALS, OUTPUT_LEVEL},
    wav, Diagnostic, Format, Frame, Result,
};
use std::path::Path;

pub const CENTERS: [i16; 4] = [125, 500, 2000, 8000];

pub struct Report {
    pub candidate: Preset,
    pub before: [f32; 10],
    pub target: [f32; 10],
    pub after: [f32; 10],
    pub error_before: f32,
    pub error_after: f32,
    pub offset: isize,
    pub correlation: f32,
    pub gains: [i16; 4],
    pub trim: i16,
}

fn filter(gains: [i16; 4]) -> Pedal {
    let mut eq = Pedal::new(Kind::Peq);
    for (band, gain) in gains.into_iter().enumerate() {
        eq.values[3 * band..3 * band + 3].copy_from_slice(&[CENTERS[band], gain, 8]);
    }
    eq
}

fn optimize(spectrum: &Spectrum, target: &[f32; 10], rate: u32, mut best: f32) -> [i16; 4] {
    let mut gains = [0; 4];
    for step in [4, 2, 1, 1] {
        for i in 0..4 {
            let start = gains;
            for delta in [-step, step] {
                let mut next = start;
                next[i] = (start[i] + delta).clamp(-6, 6);
                let response = Response::from_pedal(&filter(next), rate).unwrap();
                let error = score(target, &spectrum.bands(Some(&response)));
                if error + 0.01 < best {
                    gains = next;
                    best = error;
                }
            }
        }
    }
    gains
}

fn render(board: &Preset, format: Format, locks: Locks, dry: &[Frame]) -> Result<Vec<Frame>> {
    let mut out = dry.to_vec();
    loudness::render(board, format, locks, &mut out)?;
    if !out.as_flattened().iter().all(|x| x.is_finite()) {
        return Err("Non-finite render".into());
    }
    Ok(out)
}

pub fn analyze(
    board: &Preset,
    format: Format,
    locks: Locks,
    dry: &Path,
    reference: &Path,
) -> Result<Report> {
    format.validate()?;
    let read = |path: &Path| -> Result<Vec<Frame>> {
        let (rate, clip) = wav::read_clip(path, 500, 30_000)?;
        if rate != format.rate {
            return Err(Diagnostic::MatchRate(format.rate).into());
        }
        Ok(clip)
    };
    let src = read(dry)?;
    let goal = read(reference)?;
    fit(board, format, locks, &src, &goal)
}

fn fit(
    board: &Preset,
    format: Format,
    locks: Locks,
    dry: &[Frame],
    reference: &[Frame],
) -> Result<Report> {
    let rate = format.rate as usize;
    let mut output = render(board, format, locks, dry)?;
    let (offset, correlation) = align(&output, reference, rate);
    let start = offset.min(0).unsigned_abs();
    let other = offset.max(0) as usize;
    let n = (output.len() - start).min(reference.len() - other);
    if n < rate * 2 / 5 || !correlation.is_finite() || correlation.abs() < 0.1 {
        return Err(Diagnostic::MatchAlignment.into());
    }
    let range = start..start + n;
    let goal = &reference[other..other + n];
    let target = bands(goal, rate);
    let current = Spectrum::measure(&output[range.clone()], rate);
    let before = current.bands(None);
    let error_before = score(&target, &before);
    let mut candidate = board.clone();
    let mut after = before;
    let mut error_after = error_before;
    let mut gains = [0; 4];
    if error_before > 0.05 {
        let proposed = optimize(&current, &target, format.rate, error_before);
        if proposed != [0; 4] {
            if board.pedals().count() >= MAX_PEDALS {
                return Err(Diagnostic::PedalLimit.into());
            }
            let mut eq = filter(proposed);
            // Existing scenes sound as saved, including their original output levels.
            eq.scenes = board.scenes.map(|scene| {
                scene.map(|_| PedalScene {
                    enabled: false,
                    values: eq.values.clone(),
                })
            });
            candidate.lanes[2].push(eq);
            let corrected = render(&candidate, format, locks, dry)?;
            let measured = bands(&corrected[range.clone()], rate);
            let error = score(&target, &measured);
            if error + 0.05 < error_before {
                gains = proposed;
                after = measured;
                error_after = error;
                output = corrected;
            } else {
                candidate.lanes[2].pop();
            }
        }
    }
    let level =
        |data: &[Frame]| loudness::integrated(data, format.rate).ok_or(Diagnostic::MatchQuiet);
    let desired = (level(goal)? - level(&output[range])?)
        .round()
        .clamp(-6., 6.);
    let peak = output
        .as_flattened()
        .iter()
        .copied()
        .map(f32::abs)
        .fold(0., f32::max);
    let ceiling = (-1. - 20. * peak.log10()).floor();
    let level = f32::from(board.level_db) + desired.min(ceiling);
    if level < f32::from(OUTPUT_LEVEL.min) {
        return Err(Diagnostic::MatchPeak.into());
    }
    candidate.level_db = (level as i16).min(OUTPUT_LEVEL.max);
    let trim = candidate.level_db - board.level_db;
    candidate.validate()?;
    Ok(Report {
        candidate,
        before,
        target,
        after,
        error_before,
        error_after,
        offset,
        correlation,
        gains,
        trim,
    })
}

#[cfg(test)]
mod tests;
