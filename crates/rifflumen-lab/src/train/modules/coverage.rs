//! Check the input range a module will actually see in the assembled rig.
//! This is diagnostic only. No normalization or training uses the check DI.
use super::{Format, Frame, Pair, Preset, Rack, Result, Stage};
use rifflumen::tone_match::power_db;
use serde_json::{json, Value};

#[derive(Default)]
struct Levels {
    peak: f32,
    energy: f64,
    count: usize,
}

impl Levels {
    fn add(&mut self, sample: f32) -> f64 {
        self.peak = self.peak.max(sample.abs());
        let power = f64::from(sample).powi(2);
        self.energy += power;
        self.count += 1;
        power
    }

    fn report(&self) -> Value {
        json!({
            "peak_dbfs": power_db(f64::from(self.peak).powi(2)),
            "rms_dbfs": power_db(self.energy / self.count as f64),
        })
    }
}

pub(super) fn inspect(
    preset: &Preset,
    slot: usize,
    chain: &Pair,
    aligned_fit: &[Frame],
    drive_db: i16,
    serial: Option<&[Frame]>,
) -> Result<Value> {
    let mut prefix = preset.clone();
    let cab = Stage::Cab.supports(prefix.lanes[0][slot - 1].kind);
    prefix.lanes[0].truncate(slot - 1);
    prefix.lanes[2].clear();
    // The measured network isn't in the prefix yet. Apply its input trim
    // at the prefix output so upstream gates keep the same trigger level.
    prefix.level_db = drive_db;
    const BLOCK: usize = 128;
    let mut rack = Rack::prepare(
        &prefix,
        Format {
            rate: chain.meta.rate,
            size: BLOCK,
        },
    )?;

    // inputs() packs DI and return into separate columns. Match the worker's
    // training split, excluding the held-out tail. The IR uses the entire DI.
    let mut fit = Levels::default();
    let end = if cab {
        aligned_fit.len()
    } else {
        aligned_fit.len() * 4 / 5
    };
    for &[di, _] in &aligned_fit[..end] {
        fit.add(di);
    }
    if let Some(driven) = serial {
        for &[di, _] in &driven[..driven.len() * 4 / 5] {
            fit.add(di);
        }
    }
    let mut actual = Levels::default();
    let mut outside = 0.;
    for dry in chain.dry.chunks(BLOCK) {
        let mut block = [[0.; 2]; BLOCK];
        block[..dry.len()].copy_from_slice(dry);
        rack.process(&mut block);
        for &[l, r] in &block[..dry.len()] {
            // The mono NAM receives the stereo average. A mono IR is applied
            // independently on both channels, so opposite polarities matter.
            let channels = if cab { [l, r] } else { [(l + r) * 0.5; 2] };
            for sample in channels {
                if !sample.is_finite() {
                    return Err(format!("Non-finite input at A{slot}").into());
                }
                let energy = actual.add(sample);
                if sample.abs() > fit.peak {
                    outside += energy;
                }
            }
        }
    }
    let fraction = if actual.energy > 0. {
        outside / actual.energy
    } else {
        0.
    };
    // An isolated outlier should not dominate the warning. Linear IRs do
    // not need to learn a nonlinear transfer function at higher levels.
    let warning = !cab && fraction >= 0.01;
    if warning {
        eprintln!(
            "A{slot} | Samples above the NAM training peak carry {:.1}% of input energy",
            fraction * 100.
        );
    }
    Ok(json!({
        "fit": fit.report(),
        "chain": actual.report(),
        "energy_above_fit_peak": fraction,
        "extrapolation_warning": warning,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::train::modules::{archive, Kind, Pedal};

    fn reference() -> Result<Pair> {
        let tmp = tempfile::tempdir()?;
        let path = tmp.path().join("chain");
        let dry = vec![[0.01; 2]; 96001];
        archive::save(&path, archive::Origin::Synthetic, 48000, &dry, &dry)?;
        archive::load(&path)
    }

    #[test]
    fn measures_trim_and_prefix_without_post_output_or_holdout() -> Result<()> {
        let mut board = Preset::empty("Coverage");
        board.input_db = 6;
        board.level_db = -20;
        board.lanes[0] = vec![
            Pedal::new(Kind::Gain).with(&[6]),
            Pedal::new(Kind::Brit2204),
        ];
        board.lanes[2].push(Pedal::new(Kind::Gain).with(&[-20]));
        let pair = reference()?;
        let mut fit = vec![[0.03, 0.8]; 100];
        fit[80][0] = 0.9;
        let report = inspect(&board, 2, &pair, &fit, 0, None)?;
        for key in ["peak_dbfs", "rms_dbfs"] {
            assert!((report["chain"][key].as_f64().unwrap() + 28.).abs() < 1e-4);
        }
        assert_eq!(report["energy_above_fit_peak"], 1.);
        assert_eq!(report["extrapolation_warning"], true);
        let mut driven = [[0.05, 0.8]; 100];
        driven[80][0] = 0.9;
        let joint = inspect(&board, 2, &pair, &fit, 0, Some(&driven))?;
        assert!((joint["fit"]["peak_dbfs"].as_f64().unwrap() + 26.0206).abs() < 1e-4);
        assert_eq!(joint["energy_above_fit_peak"], 0.);
        let trimmed = inspect(&board, 2, &pair, &fit, -6, None)?;
        assert!((trimmed["chain"]["peak_dbfs"].as_f64().unwrap() + 34.).abs() < 1e-4);
        assert_eq!(trimmed["extrapolation_warning"], false);
        board.lanes[0][0].enabled = false;
        assert_eq!(
            inspect(&board, 2, &pair, &fit, 0, None)?["extrapolation_warning"],
            false
        );
        Ok(())
    }

    #[test]
    fn isolated_peaks_are_reported_without_a_warning() -> Result<()> {
        let mut board = Preset::empty("Occasional peaks");
        board.lanes[0].push(Pedal::new(Kind::GreenDrive));
        let mut pair = reference()?;
        pair.dry[96000] = [-0.1; 2];
        let report = inspect(&board, 1, &pair, &[[0.03, 0.8]; 100], 0, None)?;
        let ratio = report["energy_above_fit_peak"].as_f64().unwrap();
        assert!((ratio - 1. / 961.).abs() < 1e-8);
        assert_eq!(report["extrapolation_warning"], false);
        Ok(())
    }

    #[test]
    fn stereo_ir_and_mono_network_receive_different_inputs() -> Result<()> {
        let mut board = Preset::empty("Stereo");
        board.lanes[0].push(Pedal::new(Kind::V30));
        let mut pair = reference()?;
        pair.dry.fill([0.1, -0.1]);
        let fit = [[0.03, 0.8]; 100];
        let ir = inspect(&board, 1, &pair, &fit, 0, None)?;
        assert_eq!(ir["energy_above_fit_peak"], 1.);
        assert_eq!(ir["extrapolation_warning"], false);
        board.lanes[0][0] = Pedal::new(Kind::GreenDrive);
        let nam = inspect(&board, 1, &pair, &fit, 0, None)?;
        assert_eq!(nam["energy_above_fit_peak"], 0.);
        assert_eq!(nam["extrapolation_warning"], false);
        Ok(())
    }
}
