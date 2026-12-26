//! Offline tone matching. The original and the candidate each run through
//! the complete rack. Only the lightweight EQ search uses a predicted response.
mod analysis;
mod listening;
pub use listening::ListeningSet;
mod reference;
use analysis::Spectrum;
pub use analysis::{align, bands, power, power_db, score, BANDS};
pub use reference::{
    compare_fixed, match_reference, review_reference, Comparison, Distance, PickComparison,
    StrikeCheck, Trial, Validation,
};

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
    pub validation: Option<Validation>,
    pub before: [f32; 10],
    pub target: [f32; 10],
    pub after: [f32; 10],
    pub error_before: f32,
    pub error_after: f32,
    pub offset: isize,
    pub correlation: f32,
    pub centers: [i16; 4],
    pub gains: [i16; 4],
    pub trim: i16,
}

impl Report {
    /// Numeric fields only. No recording, filenames, device IDs or preset metadata.
    pub fn measurements(&self, rate: u32) -> serde_json::Value {
        let delta =
            |curve: [f32; 10]| std::array::from_fn::<_, 10, _>(|i| curve[i] - self.target[i]);
        let input = self.candidate.input_db;
        let change = self.validation.as_ref().map_or(0, |v| v.input_change_db);
        serde_json::json!({
            "rate":rate,
            "offset_ms":1000.*self.offset as f32/rate as f32,
            "correlation":self.correlation,
            "centers_hz":BANDS,
            "before_minus_reference_db":delta(self.before),
            "after_minus_reference_db":delta(self.after),
            "reference_relative_db":self.target,
            "spectral_error_db":[self.error_before,self.error_after],
            "validation":self.validation,
            "input_db":[input-change,input],
            "output_trim_db":self.trim,
            "eq_centers_hz":self.centers,
            "eq_db":self.gains,
        })
    }
}

fn filter(centers: [i16; 4], gains: [i16; 4]) -> Pedal {
    let mut eq = Pedal::new(Kind::Peq);
    for (band, gain) in gains.into_iter().enumerate() {
        eq.values[3 * band..3 * band + 3].copy_from_slice(&[centers[band], gain, 8]);
    }
    eq
}

struct Correction {
    centers: [i16; 4],
    gains: [i16; 4],
    error: f32,
}

fn optimize(
    spectrum: &Spectrum,
    target: &[f32; 10],
    rate: u32,
    centers: [i16; 4],
    mut best: f32,
) -> Correction {
    let mut gains = [0; 4];
    for step in [4, 2, 1, 1] {
        for i in 0..4 {
            let start = gains;
            for delta in [-step, step] {
                let mut next = start;
                next[i] = (start[i] + delta).clamp(-6, 6);
                let response = Response::from_pedal(&filter(centers, next), rate).unwrap();
                let error = score(target, &spectrum.bands(Some(&response)));
                if error + 0.01 < best {
                    gains = next;
                    best = error;
                }
            }
        }
    }
    Correction {
        centers,
        gains,
        error: best,
    }
}

// Leave the static WAV fit unchanged. For hardware references also try a
// presence band so 4 kHz can be corrected independently of the 8 kHz rolloff.
fn correction(
    spectrum: &Spectrum,
    target: &[f32; 10],
    rate: u32,
    raw: f32,
    dynamic: bool,
) -> Correction {
    let mut best = optimize(spectrum, target, rate, CENTERS, raw);
    if dynamic {
        for centers in [[125, 500, 2000, 4000], [125, 1000, 4000, 8000]] {
            if best.error < 0.1 {
                break;
            }
            let trial = optimize(spectrum, target, rate, centers, raw);
            if trial.error + 0.05 < best.error {
                best = trial;
            }
        }
    }
    best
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
    let (src, goal) = clips(format, dry, reference, 500)?;
    fit(board, format, locks, &src, &goal)
}

/// Analyze a synchronized DI and reference WAV pair using the same validation as live capture.
pub fn analyze_reference(
    board: &Preset,
    format: Format,
    locks: Locks,
    dry: &Path,
    reference: &Path,
) -> Result<Report> {
    let (src, goal) = clips(format, dry, reference, 2000)?;
    match_reference(board, format, locks, &src, &goal)
}

/// Like `analyze_reference`, but also keep the aligned renders for local listening.
pub fn review_files(
    board: &Preset,
    format: Format,
    locks: Locks,
    dry: &Path,
    reference: &Path,
) -> Result<(Report, ListeningSet)> {
    let (src, goal) = clips(format, dry, reference, 2000)?;
    review_reference(board, format, locks, &src, &goal)
}

fn clips(
    format: Format,
    dry: &Path,
    reference: &Path,
    min_ms: u32,
) -> Result<(Vec<Frame>, Vec<Frame>)> {
    format.validate()?;
    let read = |path: &Path| -> Result<Vec<Frame>> {
        let (rate, clip) = wav::read_clip(path, min_ms, 30_000)?;
        if rate != format.rate {
            return Err(Diagnostic::MatchRate(format.rate).into());
        }
        Ok(clip)
    };
    Ok((read(dry)?, read(reference)?))
}

fn fit(
    board: &Preset,
    format: Format,
    locks: Locks,
    dry: &[Frame],
    reference: &[Frame],
) -> Result<Report> {
    let output = render(board, format, locks, dry)?;
    let alignment = align(&output, reference, format.rate as usize);
    fit_aligned(
        board,
        format,
        locks,
        dry,
        reference,
        Aligned {
            output,
            alignment,
            notes: None,
        },
    )
}

struct Aligned<'a> {
    output: Vec<Frame>,
    alignment: (isize, f32),
    notes: Option<&'a reference::Notes>,
}

fn fit_aligned(
    board: &Preset,
    format: Format,
    locks: Locks,
    dry: &[Frame],
    reference: &[Frame],
    Aligned {
        mut output,
        alignment: (offset, correlation),
        notes,
    }: Aligned<'_>,
) -> Result<Report> {
    let rate = format.rate as usize;
    let start = offset.min(0).unsigned_abs();
    let other = offset.max(0) as usize;
    let n = (output.len() - start).min(reference.len() - other);
    if n < rate * 2 / 5 || !correlation.is_finite() || correlation.abs() < 0.1 {
        return Err(Diagnostic::MatchAlignment.into());
    }
    let range = start..start + n;
    let mut goal = std::borrow::Cow::Borrowed(&reference[other..other + n]);
    // The peak ceiling always covers the entire unwindowed render.
    let mut peak = reference::peak(&output);
    let dynamic = notes.is_some();
    if let Some(notes) = notes {
        notes.focus(goal.to_mut());
        notes.focus(&mut output[range.clone()]);
    }
    let target = bands(&goal, rate);
    let current = Spectrum::measure(&output[range.clone()], rate);
    let before = current.bands(None);
    let error_before = score(&target, &before);
    let mut candidate = board.clone();
    let mut after = before;
    let mut error_after = error_before;
    let mut gains = [0; 4];
    let mut centers = CENTERS;
    if error_before > 0.05 && (!dynamic || board.pedals().count() < MAX_PEDALS) {
        let proposed = correction(&current, &target, format.rate, error_before, dynamic);
        if proposed.gains != [0; 4] {
            if board.pedals().count() >= MAX_PEDALS {
                return Err(Diagnostic::PedalLimit.into());
            }
            let mut eq = filter(proposed.centers, proposed.gains);
            // Existing scenes sound as saved, including their original output levels.
            eq.scenes = board.scenes.map(|scene| {
                scene.map(|_| PedalScene {
                    enabled: false,
                    values: eq.values.clone(),
                })
            });
            candidate.lanes[2].push(eq);
            let mut corrected = render(&candidate, format, locks, dry)?;
            let corrected_peak = reference::peak(&corrected);
            if let Some(notes) = notes {
                notes.focus(&mut corrected[range.clone()]);
            }
            let measured = bands(&corrected[range.clone()], rate);
            let error = score(&target, &measured);
            if error + 0.05 < error_before {
                gains = proposed.gains;
                centers = proposed.centers;
                after = measured;
                error_after = error;
                output = corrected;
                peak = corrected_peak;
            } else {
                candidate.lanes[2].pop();
            }
        }
    }
    let level =
        |data: &[Frame]| loudness::integrated(data, format.rate).ok_or(Diagnostic::MatchQuiet);
    let desired = (level(&goal)? - level(&output[range])?)
        .round()
        .clamp(if dynamic { -18. } else { -6. }, 6.);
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
        validation: None,
        before,
        target,
        after,
        error_before,
        error_after,
        offset,
        correlation,
        centers,
        gains,
        trim,
    })
}

#[cfg(test)]
mod tests;
