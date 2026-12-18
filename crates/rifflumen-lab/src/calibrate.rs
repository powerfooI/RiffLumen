//! Fit an editable EQ and output trim to a recording of the same performance.
use crate::{analysis, compare, Frame, Result};
use rifflumen::{
    library,
    preset::{Kind, Pedal, Preset},
    wav, Format, Rack,
};
use std::{fs, path::Path};

fn score(reference: &[f32; 10], actual: &[f32; 10]) -> f32 {
    let mut error = 0.;
    let mut total = 0.;
    for (&a, &b) in reference.iter().zip(actual) {
        // Keep quiet or absent bands from dominating the fit.
        let weight = ((a.max(b) + 60.) / 40.).clamp(0., 1.);
        error += weight * (a.max(-70.) - b.max(-70.)).powi(2);
        total += weight;
    }
    (error / total.max(1.)).sqrt()
}

fn process(p: &Preset, f: Format, src: &[Frame]) -> Result<Vec<Frame>> {
    let mut rack = Rack::prepare(p, f)?;
    let mut dst = src.to_vec();
    dst.resize(src.len().next_multiple_of(f.size), [0.; 2]);
    for chunk in dst.chunks_exact_mut(f.size) {
        rack.process(chunk)
    }
    dst.truncate(src.len());
    if !dst.as_flattened().iter().all(|x| x.is_finite()) {
        return Err("Non-finite render".into());
    }
    Ok(dst)
}

fn fit(src: &[Frame], target: &[Frame], fmt: Format) -> Result<([i16; 3], f32, f32)> {
    let bands = |x: &[Frame]| analysis::bands(x, fmt.rate as usize);
    let reference = bands(target);
    let before = score(&reference, &bands(src));
    let mut best = before;
    let mut eq = [0_i16; 3];
    let mut p = Preset::empty("Fit");
    for step in [4, 2, 1, 1] {
        for band in 0..3 {
            let start = eq;
            for delta in [-step, step] {
                let mut trial = start;
                trial[band] = (trial[band] + delta).clamp(-6, 6);
                p.lanes[0] = vec![Pedal::new(Kind::Eq).with(&trial)];
                let value = score(&reference, &bands(&process(&p, fmt, src)?));
                if value + 0.001 < best {
                    eq = trial;
                    best = value
                }
            }
        }
    }
    Ok((eq, before, best))
}

pub fn run(dry: &Path, reference: &Path, preset: &Path, out: &Path) -> Result<()> {
    if out.try_exists()? {
        return Err("Use a new calibration directory".into());
    }
    let mut p = library::load(preset)?;
    let (rate, src) = compare::read(dry)?;
    let (other, target) = compare::read(reference)?;
    if other != rate {
        return Err("Mismatched sample rates".into());
    }
    let fmt = Format { rate, size: 128 };
    let signal = process(&p, fmt, &src)?;
    let (offset, correlation) = analysis::align(&signal, &target, rate as usize);
    let a = offset.min(0).unsigned_abs();
    let b = offset.max(0) as usize;
    let n = (signal.len() - a).min(target.len() - b);
    if n < rate as usize / 10 || correlation.abs() < 0.05 {
        return Err("No reliable alignment. Use the same dry performance.".into());
    }
    let goal = &target[b..b + n];
    let current = &signal[a..a + n];
    let (eq, before, _) = fit(current, goal, fmt)?;
    let mut adjusted = signal.clone();
    let mut used = [0; 3];
    let mut after = before;
    if eq != [0; 3] {
        let mut candidate = p.clone();
        candidate.lanes[2].push(Pedal::new(Kind::Eq).with(&eq));
        let y = process(&candidate, fmt, &src)?;
        let check = score(
            &analysis::bands(goal, rate as usize),
            &analysis::bands(&y[a..a + n], rate as usize),
        );
        if check < before {
            used = eq;
            after = check;
            adjusted = y;
            p = candidate;
        }
    }
    let wanted = analysis::measure(goal, rate, None);
    let heard = analysis::measure(&adjusted[a..a + n], rate, None);
    let gain = wanted
        .lufs
        .zip(heard.lufs)
        .map_or(wanted.rms_dbfs - heard.rms_dbfs, |(x, y)| x - y);
    let old = p.level_db;
    let peak = adjusted
        .as_flattened()
        .iter()
        .fold(0_f32, |v, x| v.max(x.abs()));
    let ceiling = (-1. - 20. * peak.log10()).floor();
    p.level_db = (old + gain.round().clamp(-12., 12.).min(ceiling).max(-72.) as i16).clamp(-48, 24);
    fs::create_dir(out)?;
    library::save(&p, &out.join("candidate.json"), false)?;
    let wet = out.join("candidate.wav");
    wav::render(Rack::prepare(&p, fmt)?, dry, &wet, 1., true)?;
    let report = serde_json::json!({
        "eq_db":used,"frequencies_hz":[120,800,3200],"trim_db":p.level_db-old,
        "band_error_before_db":before,"band_error_after_db":after,
        "reference_delay_frames":offset,"correlation":correlation,"fit_frames":n
    });
    fs::write(out.join("fit.json"), serde_json::to_vec_pretty(&report)?)?;
    println!("{report}");
    compare::run(
        reference,
        &wet,
        &out.join("listen"),
        &["--offset".into(), (-offset).to_string()],
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn recovers_a_known_tone_change_and_leaves_identical_audio_alone() {
        let f = Format {
            rate: 48000,
            size: 128,
        };
        let x: Vec<_> = rifflumen::practice::loudness::reference(f.rate)
            .iter()
            .take(12000)
            .map(|s| [*s; 2])
            .collect();
        let mut p = Preset::empty("Reference");
        p.lanes[0].push(Pedal::new(Kind::Eq).with(&[4, -3, 2]));
        let y = process(&p, f, &x).unwrap();
        let (_, before, after) = fit(&x, &y, f).unwrap();
        assert!(after < before * 0.45, "{before} {after}");
        assert_eq!(fit(&x, &x, f).unwrap().0, [0; 3]);
    }
}
