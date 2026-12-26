//! Evaluate frozen renders on one timeline. No fitting or per-candidate
//! alignment. The first passage establishes delay, the rest checks drift.
use super::*;
use serde::Deserialize;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Distance {
    pub spectrum_db: f32,
    pub envelope_db: f32,
    pub loudness_lu: f32,
    pub crest_db: f32,
    pub stereo_db: f32,
    pub returns_db: Option<f32>,
    pub attack_db: Option<f32>,
    pub sustain_db: Option<f32>,
    pub octave_delta_db: [f32; 10],
}

#[derive(Serialize, Deserialize)]
pub struct Comparison {
    pub offset_frames: isize,
    pub correlation: f32,
    pub second_offset_frames: isize,
    pub second_correlation: f32,
    pub picks_per_group: usize,
    pub reference_attack_span_db: Option<f32>,
    pub original: Distance,
    pub candidate: Distance,
}
/// Use the same synchronized DI for both software versions. Only request
/// listening buffers when the caller explicitly intends to audition the take.
pub fn compare_fixed(
    rate: u32,
    dry: &[Frame],
    target: &[Frame],
    base: &[Frame],
    trial: &[Frame],
    anchor: Option<isize>,
    listen: bool,
) -> Result<(Comparison, Option<ListeningSet>)> {
    let hz = rate as usize;
    Format { rate, size: 128 }.validate()?;
    let len = dry.len();
    if !(2 * hz..=30 * hz).contains(&len)
        || [dry, target, base, trial]
            .iter()
            .any(|x| x.len() != len || x.as_flattened().iter().any(|s| !s.is_finite()))
    {
        return Err("Expected four finite synchronized clips of 2–30 seconds".into());
    }
    if peak(dry).max(peak(target)) >= 0.9999 {
        return Err(Diagnostic::MatchClipped.into());
    }
    let split = len * 3 / 5;
    let train = split.min(5 * hz);
    let (offset_frames, correlation) = if let Some(lag) = anchor {
        // A single sustained pitch can shift the largest correlation peak by
        // whole periods. Reuse an independently measured broadband latency.
        let k = lag.unsigned_abs();
        if k > hz / 2 {
            return Err(Diagnostic::MatchAlignment.into());
        }
        let x = &base[lag.min(0).unsigned_abs()..][..train - k];
        let y = &target[lag.max(0) as usize..][..train - k];
        let dot = x
            .as_flattened()
            .iter()
            .zip(y.as_flattened())
            .map(|(&x, &y)| f64::from(x) * f64::from(y))
            .sum::<f64>();
        let norm = 2. * x.len() as f64 * (energy(x) * energy(y)).sqrt();
        (lag, (dot / norm.max(1e-15)) as f32)
    } else {
        align(&base[..train], &target[..train], hz)
    };
    if !correlation.is_finite() || correlation.abs() < 0.1 {
        return Err(Diagnostic::MatchAlignment.into());
    }
    let a = offset_frames.min(0).unsigned_abs();
    let b = offset_frames.max(0) as usize;
    let n = len - a.max(b);
    let dry = &dry[a..a + n];
    let goal = &target[b..b + n];
    let original = &base[a..a + n];
    let candidate = &trial[a..a + n];
    let holdout = split - a.max(b);
    if [dry, goal]
        .iter()
        .any(|x| !active(&x[..holdout], hz) || !active(&x[holdout..], hz))
    {
        return Err(Diagnostic::MatchPassage.into());
    }
    // A short burst at the start of the holdout can satisfy the
    // correlation check even if the device stops returning samples.
    // Count only sustained digital silence underneath an active DI.
    let hop = hz / 50;
    let floor = (dry.chunks_exact(hop).map(energy).fold(0., f64::max) * 1e-3).max(1e-7);
    let mut missing = 0;
    for (di, wet) in dry.chunks_exact(hop).zip(goal.chunks_exact(hop)) {
        if energy(di) > floor && energy(wet) < 1e-12 {
            missing += 1;
            if missing >= 5 {
                return Err(Diagnostic::MatchPassage.into());
            }
        } else {
            missing = 0;
        }
    }
    let (second_offset_frames, second_correlation) =
        align(&original[holdout..], &goal[holdout..], hz);
    if !second_correlation.is_finite()
        || second_correlation.abs() < 0.1
        || second_offset_frames.unsigned_abs() > hz / 50
    {
        return Err(Diagnostic::MatchDrift.into());
    }
    // Nothing is trained in this comparison. Use all eligible attacks.
    let notes = Notes::new(dry, hz);
    let picks = Picks::detect(dry, hz);
    let p = picks
        .as_ref()
        .and_then(|x| x.compare(goal, original, candidate));
    let level = |x: &[Frame]| loudness::integrated(x, rate).ok_or(Diagnostic::MatchQuiet);
    let target_lu = level(goal)?;
    let target_bands = bands(goal, hz);
    let target_rest = notes.return_level(goal);
    let measure = |audio: &[Frame], i: usize| -> Result<Distance> {
        let spectrum = bands(audio, hz);
        Ok(Distance {
            spectrum_db: score(&target_bands, &spectrum),
            octave_delta_db: std::array::from_fn(|k| spectrum[k] - target_bands[k]),
            envelope_db: envelope_error(goal, audio, hz),
            loudness_lu: level(audio)? - target_lu,
            crest_db: crest(audio) - crest(goal),
            stereo_db: width(audio) - width(goal),
            returns_db: target_rest
                .zip(notes.return_level(audio))
                .map(|(a, b)| b - a),
            attack_db: p.as_ref().map(|v| v.attack_delta_db[i]),
            sustain_db: p.as_ref().and_then(|v| v.sustain_delta_db.map(|d| d[i])),
        })
    };
    let result = Comparison {
        offset_frames,
        correlation,
        second_offset_frames,
        second_correlation,
        picks_per_group: p.as_ref().map_or(0, |v| v.picks_per_group),
        reference_attack_span_db: p.as_ref().map(|v| v.reference_span_db),
        original: measure(original, 0)?,
        candidate: measure(candidate, 1)?,
    };
    let audio = if listen {
        let mut set = ListeningSet::new([goal, original, candidate], rate, true, correlation < 0.)?;
        set.loops = picks.map(|p| p.loops(0));
        Some(set)
    } else {
        None
    };
    Ok((result, audio))
}
