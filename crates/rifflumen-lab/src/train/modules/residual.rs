//! Correct one broad, repeatable residual in the USB training response.
//! Both measurement windows come from the fit probe, never from a check.
use super::{Assembly, Kind, Pair, Pedal, Preset, Result};
use crate::train::render;
use rifflumen::tone_match::{bands, BANDS};
use serde_json::{json, Value};

// Use only the guitar/cabinet passband. Normalizing the correction by
// out-of-band rumble or ultrasonic noise biases the middle octaves.
fn score(goal: &[f32; 10], actual: &[f32; 10]) -> f32 {
    let error: f32 = (2..=8)
        .map(|i| (goal[i].max(-60.) - actual[i].max(-60.)).powi(2))
        .sum();
    (error / 7.).sqrt()
}

pub(super) fn apply(assembly: &mut Assembly, fit: &Pair) -> Result<Option<Value>> {
    let rate = fit.meta.rate;
    let split = fit.dry.len() * 4 / 5;
    let raw = render(&assembly.stack, rate, &fit.dry)?;
    let measure = |signal: &[_]| bands(signal, rate as usize);
    let goal = measure(&fit.target[..split]);
    let current = measure(&raw[..split]);
    let before = score(&goal, &current);
    // Exclude rumble, the noise floor and the last octave near Nyquist.
    let mut best = before;
    let mut choice = None;
    for i in 2..=8 {
        if goal[i].min(current[i]) < -60. || (goal[i] - current[i]).abs() < 0.5 {
            continue;
        }
        let mut eq = Preset::empty("Residual");
        let freq = BANDS[i] as i16;
        for step in 1..=3 {
            let gain = step * (goal[i] - current[i]).signum() as i16;
            let pedal = Pedal::new(Kind::Peak).with(&[freq, gain, 8]);
            eq.lanes[0] = vec![pedal];
            let filtered = render(&eq, rate, &raw)?;
            let error = score(&goal, &measure(&filtered[..split]));
            if error < best {
                best = error;
                choice = Some((eq.lanes[0][0].clone(), measure(&filtered[split..])));
            }
        }
    }
    let Some((pedal, tail)) = choice else {
        return Ok(None);
    };
    let target = measure(&fit.target[split..]);
    let old = score(&target, &measure(&raw[split..]));
    let new = score(&target, &tail);
    if best + 0.05 >= before || new + 0.05 >= old {
        return Ok(None);
    }
    let report = json!({"frequency_hz":pedal.values[0], "gain_db":pedal.values[1], "q":0.8,
                        "fit_error_db":[before,best],"fit_tail_error_db":[old,new]});
    println!("Serial residual EQ | {report}");
    assembly.stack.lanes[0].push(pedal.clone());
    assembly.candidate.lanes[2].insert(0, pedal);
    assembly.candidate.validate()?;
    Ok(Some(report))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::excite::stimulus;
    use rifflumen_lab::archive::{self, Origin};

    #[test]
    fn correction_needs_consistent_fit_and_tail_and_does_not_rewrite_the_cab() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let path = tmp.path().join("fit");
        let dry = stimulus(715, 3, 0);
        let mut reference = Preset::empty("Response");
        reference.lanes[0].push(Pedal::new(Kind::Peak).with(&[2000, 3, 8]));
        let wet = render(&reference, 48000, &dry)?;
        archive::save(&path, Origin::Synthetic, 48000, &dry, &wet)?;
        let mut fit = archive::load(&path)?;
        let mut board = Preset::empty("Test");
        board.lanes[2].push(Pedal::new(Kind::Concert));
        let mut rig = Assembly::new(&board, None)?;
        let split = dry.len() * 4 / 5;
        fit.target[split..].copy_from_slice(&dry[split..]);
        assert!(apply(&mut rig, &fit)?.is_none());
        assert_eq!(rig.candidate.lanes, board.lanes);
        fit.target = wet;
        let report = apply(&mut rig, &fit)?.unwrap();
        assert_eq!(report["frequency_hz"], 2000);
        assert_eq!(report["gain_db"], 3);
        assert_eq!(rig.stack.lanes[0][0], rig.candidate.lanes[2][0]);
        assert_eq!(rig.candidate.lanes[2][1], board.lanes[2][0]);
        assert_eq!(rig.candidate.lanes[0], board.lanes[0]);
        Ok(())
    }
}
