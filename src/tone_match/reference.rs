//! Fit the front-end drive and POST EQ on the beginning of the performance.
//! Reserve the last 40% for a single accept/reject test. Keep the rack running
//! across the split so that reverb, gain reduction and echoes retain their state.
mod fixed;
mod notes;
pub use fixed::{compare_fixed, Comparison, Distance};
mod picking;
use super::*;
use crate::{
    dsp::locks::Lock,
    preset::{INPUT_TRIM, STRIKE_INPUT_DB},
};
use notes::strike_path;
pub(super) use notes::Notes;
pub use notes::StrikeCheck;
pub use picking::PickComparison;
use picking::Picks;
use serde::Serialize;
use std::ops::Range;

#[derive(Clone, Debug, Serialize)]
pub struct Validation {
    pub trial: Trial,
    pub input_change_db: i16,
    pub input_locked: bool,
    pub held_out_frames: usize,
    /// Residual offset after applying the training alignment, in frames.
    pub held_out_offset: isize,
    pub held_out_correlation: f32,
    pub needs_pause: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub picking: Option<PickComparison>,
    /// Original and proposed sound relative to the reference, before rejection.
    pub body_delta_db: [f32; 2],
    pub presence_delta_db: [f32; 2],
    pub return_delta_db: Option<[f32; 2]>,
    pub envelope_before_db: f32,
    pub envelope_after_db: f32,
    pub loudness_before_lu: f32,
    pub loudness_after_lu: f32,
    pub crest_before_db: f32,
    pub crest_after_db: f32,
    pub width_before_db: f32,
    pub width_after_db: f32,
    pub rejected: bool,
}

/// Preserve the proposed correction for diagnosis, even if the check fails.
#[derive(Clone, Debug, Serialize)]
pub struct Trial {
    pub input_db: i16,
    pub output_db: i16,
    pub eq_centers_hz: [i16; 4],
    pub eq_db: [i16; 4],
    pub relative_bands_db: [f32; 10],
    pub spectral_error_db: f32,
    pub envelope_error_db: f32,
    pub loudness_delta_lu: f32,
    pub training_error_db: f32,
    pub training_corrected_db: f32,
    pub peak_dbfs: f32,
    /// Measured against the current preset, before accepting the trial.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub strike: Option<StrikeCheck>,
}

pub(super) fn peak(data: &[Frame]) -> f32 {
    data.as_flattened().iter().fold(0f32, |p, x| p.max(x.abs()))
}

fn energy(data: &[Frame]) -> f64 {
    data.iter().copied().map(power).sum::<f64>() / data.len() as f64
}

// Relative 20 ms energy changes. Remove the constant level difference so
// turning up the output alone cannot improve the dynamics score.
fn envelope_error(goal: &[Frame], data: &[Frame], rate: usize) -> f32 {
    let hop = rate / 50;
    let mut count = 0.;
    let mut sum = 0.;
    let mut squares = 0.;
    let floor = energy(goal) * 0.001;
    for (a, b) in goal.chunks_exact(hop).zip(data.chunks_exact(hop)) {
        let p = energy(a);
        if p > floor {
            let d = f64::from(power_db(energy(b)) - power_db(p));
            count += 1.;
            sum += d;
            squares += d * d;
        }
    }
    if count == 0. {
        return 0.;
    }
    ((squares / count - (sum / count).powi(2)).max(0.) as f32).sqrt()
}

fn crest(x: &[Frame]) -> f32 {
    power_db(f64::from(peak(x)).powi(2)) - power_db(energy(x))
}

// Side energy as a fraction of total energy. Cap below -60 dB for mono.
fn width(x: &[Frame]) -> f32 {
    let side: f64 = x
        .iter()
        .map(|[l, r]| (f64::from(*l) - f64::from(*r)).powi(2) * 0.25)
        .sum();
    power_db(side / (x.len() as f64 * energy(x)).max(1e-18)).max(-60.)
}

fn active(data: &[Frame], rate: usize) -> bool {
    data.chunks_exact(rate / 50)
        .filter(|x| energy(x) > 1e-7)
        .take(8)
        .count()
        == 8
}

fn loss(spectrum: f32, envelope: f32) -> f32 {
    spectrum.hypot(envelope)
}

struct Passage<'a> {
    dry: &'a [Frame],
    goal: &'a [Frame],
    notes: Notes,
    start: usize,
    format: Format,
    locks: Locks,
}

impl Passage<'_> {
    fn drive(&self, board: &Preset, original: &[Frame], strike: bool) -> Result<Preset> {
        let mut best = board.clone();
        if self.locks.get(Lock::Input).is_some()
            || !board.pedals().any(|p| {
                p.enabled
                    && matches!(
                        p.kind,
                        Kind::Brit2204
                            | Kind::Stack
                            | Kind::Strike
                            | Kind::Crunch
                            | Kind::GreenDrive
                            | Kind::Distortion
                            | Kind::Overdrive
                    )
            })
        {
            return Ok(best);
        }
        let rate = self.format.rate as usize;
        let mut goal = self.goal.to_vec();
        self.notes.focus(&mut goal);
        let target = bands(&goal, rate);
        let picks = Picks::detect(&self.dry[self.start..self.start + self.goal.len()], rate);
        let error = |audio: &[Frame]| {
            let mut part = audio[self.start..self.start + goal.len()].to_vec();
            let attack = picks
                .as_ref()
                .and_then(|p| p.attack_error(self.goal, &part))
                .unwrap_or(0.);
            self.notes.focus(&mut part);
            // Evaluate drive *after* accounting for correctable static colour.
            // Otherwise a cabinet tilt alone can make the search add distortion.
            let measured = Spectrum::measure(&part, rate);
            let raw = score(&target, &measured.bands(None));
            let residual = if board.pedals().count() < MAX_PEDALS && raw > 0.05 {
                correction(&measured, &target, self.format.rate, raw, true).error
            } else {
                raw
            };
            loss(residual, 1.5 * envelope_error(&goal, &part, rate)).hypot(0.75 * attack)
                + 0.08 * raw
        };
        let mut cost = error(original);
        // The retuned factory drive is the upper bound for automatic boosts.
        // A player who has already dialed in more drive can still keep it.
        let ceiling = if strike {
            STRIKE_INPUT_DB.max(board.input_db)
        } else {
            INPUT_TRIM.max
        };
        // Explore bounded pre-distortion gain only. Do not change global
        // instrument calibration or train a level-dependent EQ in its place.
        for step in [6, 3, 1] {
            let center = best.input_db;
            for delta in [-step, step] {
                let mut next = board.clone();
                next.input_db = (center + delta).clamp(INPUT_TRIM.min, ceiling);
                if next.input_db == best.input_db || next.input_db == board.input_db {
                    continue;
                }
                let audio = render(&next, self.format, self.locks, self.dry)?;
                let trial = error(&audio);
                if trial + 0.04 < cost {
                    best = next;
                    cost = trial;
                }
            }
        }
        Ok(best)
    }
}

/// Analyze two synchronized takes without writing any audio or changing the preset.
/// Positive level, crest and width deltas mean the software exceeds the target.
/// The returned spectral curves and errors are for the held-out passage.
pub fn match_reference(
    board: &Preset,
    format: Format,
    locks: Locks,
    dry: &[Frame],
    reference: &[Frame],
) -> Result<Report> {
    measure(board, format, locks, dry, reference, |_, _, _, _| Ok(())).map(|(report, ())| report)
}

/// Only explicit desktop reviews retain audio. The CLI and the serialized
/// measurements never own these buffers. The third clip is the measured
/// trial even when the candidate has been reverted for safety.
pub fn review_reference(
    board: &Preset,
    format: Format,
    locks: Locks,
    dry: &[Frame],
    reference: &[Frame],
) -> Result<(Report, ListeningSet)> {
    measure(
        board,
        format,
        locks,
        dry,
        reference,
        |clips, changed, inverted, loops| {
            let mut set = ListeningSet::new(clips, format.rate, changed, inverted)?;
            set.loops = loops;
            Ok(set)
        },
    )
}

fn measure<T>(
    board: &Preset,
    format: Format,
    locks: Locks,
    dry: &[Frame],
    reference: &[Frame],
    retain: impl FnOnce([&[Frame]; 3], bool, bool, Option<[Range<usize>; 2]>) -> Result<T>,
) -> Result<(Report, T)> {
    format.validate()?;
    let rate = format.rate as usize;
    for data in [dry, reference] {
        if !(2 * rate..=30 * rate).contains(&data.len()) {
            return Err(Diagnostic::ClipFormat(2000, 30000).into());
        }
        if data
            .as_flattened()
            .iter()
            .any(|v| !v.is_finite() || v.abs() >= 0.9999)
        {
            return Err(Diagnostic::MatchClipped.into());
        }
    }
    let baseline = render(board, format, locks, dry)?;
    let len = dry.len().min(reference.len());
    let split = len * 3 / 5;
    let fit_len = split.min(rate * 5);
    let alignment = align(&baseline[..fit_len], &reference[..fit_len], rate);
    let (offset, correlation) = alignment;
    if !correlation.is_finite() || correlation.abs() < 0.1 {
        return Err(Diagnostic::MatchAlignment.into());
    }
    let a = offset.min(0).unsigned_abs();
    let b = offset.max(0) as usize;
    let n = (baseline.len() - a).min(reference.len() - b);
    let train = fit_len - a.max(b);
    let holdout = split - a.max(b);
    let goal = &reference[b + holdout..b + n];
    if !active(&dry[a..a + train], rate)
        || !active(&dry[a + holdout..a + n], rate)
        || !active(goal, rate)
        || !active(&reference[b..b + train], rate)
    {
        return Err(Diagnostic::MatchPassage.into());
    }
    // A good match at the start does not rule out a splice or clock slip.
    // Check the original rack, never the candidate, and do not realign the
    // validation data to hide a timing change. Allow one 20 ms analysis hop
    // for differences in filter phase and pick attack.
    let original = &baseline[a + holdout..a + n];
    let (held_out_offset, held_out_correlation) = align(original, goal, rate);
    if !held_out_correlation.is_finite()
        || held_out_correlation.abs() < 0.1
        || held_out_offset.unsigned_abs() > rate / 50
    {
        return Err(Diagnostic::MatchDrift.into());
    }
    let strike = strike_path(board);
    let passage = Passage {
        dry: &dry[..fit_len],
        goal: &reference[b..b + train],
        notes: Notes::new(&dry[a..a + train], rate),
        start: a,
        format,
        locks,
    };
    let front = passage.drive(board, &baseline, strike)?;
    let result = fit_aligned(
        &front,
        format,
        locks,
        passage.dry,
        &reference[..fit_len],
        Aligned {
            output: render(&front, format, locks, passage.dry)?,
            alignment,
            notes: Some(&passage.notes),
        },
    )?;
    let mut candidate = result.candidate;
    let mut output = render(&candidate, format, locks, dry)?;
    // A later, harder note can exceed the peak observed during the fit.
    let excess = (20. * peak(&output).log10() + 1.).ceil().max(0.) as i16;
    if excess > 0 {
        candidate.level_db = candidate.level_db.saturating_sub(excess);
        if candidate.level_db < OUTPUT_LEVEL.min {
            return Err(Diagnostic::MatchPeak.into());
        }
        output = render(&candidate, format, locks, dry)?;
    }
    let adjusted = &output[a + holdout..a + n];
    let before = bands(original, rate);
    let target = bands(goal, rate);
    let after = bands(adjusted, rate);
    let error_before = score(&target, &before);
    let error_after = score(&target, &after);
    let e0 = envelope_error(goal, original, rate);
    let e1 = envelope_error(goal, adjusted, rate);
    let level = |x| loudness::integrated(x, format.rate).ok_or(Diagnostic::MatchQuiet);
    let target_level = level(goal)?;
    let l0 = level(original)? - target_level;
    let l1 = level(adjusted)? - target_level;
    let picks = Picks::detect(&dry[a + holdout..a + n], rate);
    let picking = picks
        .as_ref()
        .and_then(|p| p.compare(goal, original, adjusted));
    let shape = front.input_db != board.input_db || result.gains != [0; 4];
    let improves = if shape {
        loss(error_after, e1) + 0.05 < loss(error_before, e0)
            && !picking.as_ref().is_some_and(PickComparison::regressed)
            && e1 <= e0 + 0.25
            && error_after <= error_before + 0.1
            && l1.abs() <= l0.abs() + 0.5
    } else {
        l1.abs() + 0.1 < l0.abs()
    };
    let notes = Notes::new(&dry[a + holdout..a + n], rate);
    let check = strike.then(|| notes.check_strike(original, adjusted, rate));
    let return_delta_db = notes.return_level(goal).and_then(|target| {
        Some([
            notes.return_level(original)? - target,
            notes.return_level(adjusted)? - target,
        ])
    });
    let band_delta = |index: usize| {
        let pair = |curve: &[f32; 10]| {
            power_db(
                curve[index..index + 2]
                    .iter()
                    .map(|db| 10f64.powf(f64::from(*db) / 10.))
                    .sum(),
            )
        };
        [pair(&before) - pair(&target), pair(&after) - pair(&target)]
    };
    // A level-only trim scales the notes and their tails equally. For a
    // change to the drive or EQ, verify audible returns before offering it.
    let needs_pause = shape
        && check.as_ref().is_some_and(|c| c.return_change_db.is_none())
        && board.lanes[2].iter().any(|p| {
            p.enabled && matches!(p.kind, Kind::DualDelay | Kind::Concert) && p.values[2] > 0
        });
    let rejected = &candidate != board
        && (!improves
            || needs_pause
            || check
                .as_ref()
                .is_some_and(|c| c.too_dark() || c.louder_returns()));
    let trial = Trial {
        input_db: candidate.input_db,
        output_db: candidate.level_db,
        eq_centers_hz: result.centers,
        eq_db: result.gains,
        relative_bands_db: after,
        spectral_error_db: error_after,
        envelope_error_db: e1,
        loudness_delta_lu: l1,
        training_error_db: result.error_before,
        training_corrected_db: result.error_after,
        strike: check,
        peak_dbfs: 20. * peak(&output).max(1e-9).log10(),
    };
    let accepted = if rejected { original } else { adjusted };
    let audio = retain(
        [&reference[b..b + n], &baseline[a..a + n], &output[a..a + n]],
        &candidate != board,
        correlation < 0.,
        picks.map(|p| p.loops(holdout)),
    )?;
    if rejected {
        candidate = board.clone();
    }
    candidate.validate()?;
    Ok((
        Report {
            validation: Some(Validation {
                trial,
                input_change_db: candidate.input_db - board.input_db,
                input_locked: locks.get(Lock::Input).is_some(),
                held_out_frames: goal.len(),
                held_out_offset,
                held_out_correlation,
                needs_pause,
                picking,
                body_delta_db: band_delta(2),
                presence_delta_db: band_delta(6),
                return_delta_db,
                envelope_before_db: e0,
                envelope_after_db: if rejected { e0 } else { e1 },
                loudness_before_lu: l0,
                loudness_after_lu: if rejected { l0 } else { l1 },
                crest_before_db: crest(original) - crest(goal),
                crest_after_db: crest(accepted) - crest(goal),
                width_before_db: width(original) - width(goal),
                width_after_db: width(accepted) - width(goal),
                rejected,
            }),
            trim: candidate.level_db - board.level_db,
            candidate,
            before,
            target,
            after: if rejected { before } else { after },
            error_before,
            error_after: if rejected { error_before } else { error_after },
            offset,
            correlation,
            centers: result.centers,
            gains: if rejected { [0; 4] } else { result.gains },
        },
        audio,
    ))
}
