use super::*;
use crate::excite::stimulus;

fn route() -> Route {
    Route {
        interface: "Test loop".into(),
        device_fingerprint: "test".into(),
        send: 3,
        receive: 1,
        inputs: 8,
        outputs: 8,
    }
}

fn cable(mut data: Vec<f32>) -> Result<Vec<f32>> {
    assert!(data.iter().all(|x| x.abs() <= 0.025));
    assert!(data.iter().take(RATE / 2).all(|&x| x == 0.));
    data.rotate_right(173);
    data.iter_mut().for_each(|x| *x *= -0.5);
    Ok(data)
}

fn cabinet(data: Vec<f32>) -> Result<Vec<f32>> {
    let signal = cable(data)?;
    Ok(signal
        .iter()
        .enumerate()
        .map(|(i, x)| {
            let at = |n| i.checked_sub(n).map_or(0., |k| signal[k]);
            0.19 * x - 0.8 * at(13) + 0.31 * at(755)
        })
        .collect())
}

#[test]
fn calibrated_session_preserves_cabinet_arrival_and_checks_before_planning() -> Result<()> {
    let temp = tempfile::tempdir()?;
    let root = temp.path().join("strike");
    take::record(&root, "bypass", route(), cable)?;
    let (cal, _) = calibration(&root)?;
    assert_eq!(cal.delay, 173);
    assert_eq!(cal.gain, -0.5);
    assert_eq!(fs::read_dir(&root)?.count(), 1);
    let chain = temp.path().join("complete");
    let picks = temp.path().join("single-notes");
    for (i, dir) in [&chain, &picks].into_iter().enumerate() {
        let dry = stimulus(481 + i as u32, 3, i);
        let wet = stimulus(181 + i as u32, 3, i);
        archive::save(dir, Origin::Device, RATE as u32, &dry, &wet)?;
    }
    take::record(&root, "cab", route(), cabinet)?;
    let fit = archive::load(&root.join("cab/fit"))?;
    for (i, y) in fit.target.iter().enumerate() {
        let at = |n| i.checked_sub(n).map_or(0., |j| fit.dry[j][0]);
        assert!((y[0] - (0.19 * at(0) - 0.8 * at(13) + 0.31 * at(755))).abs() < 1e-8);
    }
    status(&root)?;
    assert!(plan(&root, &chain, None, false).is_err());
    assert!(!root.join("plan.json").exists());
    plan(&root, &chain, None, true)?;
    for (stage, drive) in [("amp", 95.), ("drive", 155.)] {
        take::record(&root, stage, route(), |data| {
            // The cable inverts and attenuates each measured effect.
            Ok(cable(data)?
                .iter()
                .map(|x| 0.04 * (x * 2. * drive).tanh())
                .collect())
        })?;
    }
    assert!(plan(&root, &chain, Some(&chain), false).is_err());
    assert!(!root.join("plan.json").exists());
    plan(&root, &chain, Some(&picks), false)?;
    let data: serde_json::Value = serde_json::from_slice(&fs::read(root.join("plan.json"))?)?;
    for (stage, slot) in STAGES.into_iter().zip(3..) {
        assert_eq!(data[stage]["slot"], slot);
        assert_eq!(data[stage]["delay_frames"], 0);
    }
    assert!(plan(&root, &chain, None, false).is_err());
    // A different, independently valid reference cannot be silently
    // substituted after the user has prepared a plan for training.
    fs::rename(&picks, temp.path().join("original-picks"))?;
    archive::save(
        &picks,
        Origin::Device,
        RATE as u32,
        &stimulus(641, 3, 1),
        &stimulus(125, 3, 1),
    )?;
    let err = crate::train::modules::validate_plan(&root, &fs::read(root.join("plan.json"))?)
        .unwrap_err();
    assert!(err.to_string().contains("recording changed"));
    fs::copy(
        root.join("drive/capture.json"),
        root.join("amp/capture.json"),
    )?;
    assert!(status(&root).is_err());
    Ok(())
}

#[test]
fn refuses_wrong_routes_direct_returns_drift_and_partial_takes() -> Result<()> {
    let temp = tempfile::tempdir()?;
    let root = temp.path().join("strike");
    let never = |_| -> Result<Vec<f32>> { panic!("must not exchange audio") };
    for send in [0, 1, 2, 9] {
        assert!(take::record(&root, "bypass", Route { send, ..route() }, never).is_err());
    }
    assert!(take::record(&root, "drive", route(), never).is_err());
    for fault in [
        "gain",
        "polarity",
        "lag",
        "zero block",
        "nonlinear",
        "short",
        "low",
    ] {
        let mut count = 0;
        assert!(
            take::record(&root, "bypass", route(), |data| {
                let mut y = cable(data)?;
                count += 1;
                assert_eq!(count, 1);
                assert_eq!(y.len(), 6 * RATE);
                if fault == "short" {
                    y.pop();
                } else {
                    let y = &mut y[3 * RATE..];
                    match fault {
                        "low" => y.iter_mut().for_each(|v| *v *= 0.02),
                        "gain" => y.iter_mut().for_each(|v| *v *= 1.05),
                        "polarity" => y.iter_mut().for_each(|v| *v = -*v),
                        "lag" => y.rotate_right(1),
                        "zero block" => y[36777..36905].fill(0.),
                        _ => y.iter_mut().for_each(|v| *v = (*v * 500.).tanh() * 0.01),
                    }
                }
                Ok(y)
            })
            .is_err(),
            "{fault}"
        );
        assert!(!root.exists());
    }
    take::record(&root, "bypass", route(), cable)?;
    assert!(take::record(&root, "bypass", route(), never).is_err());
    assert!(take::record(&root, "amp", Route { send: 4, ..route() }, never).is_err());
    assert!(take::record(
        &root,
        "amp",
        Route {
            device_fingerprint: "other".into(),
            ..route()
        },
        never
    )
    .is_err());
    for stage in STAGES {
        let mut sends = 0;
        let result = take::record(&root, stage, route(), |data| {
            sends += 1;
            cable(data)
        });
        assert!(result.unwrap_err().to_string().contains("direct copy"));
        assert_eq!(sends, 1);
    }
    for fault in ["lag", "polarity", "short", "overload"] {
        assert!(
            take::record(&root, "cab", route(), |data| {
                let mut y = cabinet(data)?;
                if y.len() > 3 * RATE {
                    let check = &mut y[RATE * 9..];
                    match fault {
                        "lag" => check.rotate_right(12),
                        "polarity" => check.iter_mut().for_each(|x| *x = -*x),
                        "short" => y.truncate(150),
                        _ => check[RATE] = 1.,
                    }
                }
                Ok(y)
            })
            .is_err(),
            "{fault}"
        );
        assert_eq!(fs::read_dir(&root)?.count(), 1);
    }
    take::record(&root, "cab", route(), cabinet)?;
    assert!(take::record(&root, "cab", route(), never).is_err());
    Ok(())
}

#[test]
fn no_implicit_arming_or_unknown_stage() {
    for args in [
        "take nowhere cab default 3 1",
        "take nowhere cab default 3 1 --arm",
        "take nowhere typo default 3 1 --arm-isolated-send",
        "take nowhere cab default 1 1 --arm-isolated-send",
        "diagnose default 3 1",
        "diagnose default 3 1 --yes",
        "preflight default 3 1 --arm-isolated-send",
    ] {
        assert!(run(&args
            .split_whitespace()
            .map(str::to_string)
            .collect::<Vec<_>>())
        .is_err());
    }
}

#[test]
fn guided_cabinet_rebuilds_a_known_rig_without_manual_timing() -> Result<()> {
    use rifflumen::{preset, Format, Frame, Rack};
    let temp = tempfile::tempdir()?;
    let root = temp.path().join("session");
    let rig = preset::factory(4);
    let mut cab = preset::Preset::empty("Isolated cabinet");
    cab.lanes[0].push(rig.lanes[0][4].clone());
    let render = |preset: &preset::Preset, data: &mut [Frame]| -> Result<()> {
        let mut rack = Rack::prepare(
            preset,
            Format {
                rate: RATE as u32,
                size: 128,
            },
        )?;
        for block in data.as_chunks_mut::<128>().0 {
            rack.process(block);
        }
        Ok(())
    };
    take::record(&root, "bypass", route(), cable)?;
    take::record(&root, "cab", route(), |data| {
        let mut frames: Vec<_> = cable(data)?.into_iter().map(|v| [v; 2]).collect();
        render(&cab, &mut frames)?;
        Ok(frames.into_iter().map(|x| x[0]).collect())
    })?;
    let chain = temp.path().join("comparison");
    let dry = stimulus(4283, 3, 2);
    let mut wet = dry.clone();
    render(&rig, &mut wet)?;
    archive::save(&chain, Origin::Device, RATE as u32, &dry, &wet)?;
    plan(&root, &chain, None, true)?;
    let review = root.join("reviewed");
    crate::train::modules::run(&[
        root.join("cab-plan.json").display().to_string(),
        review.display().to_string(),
    ])?;
    let data: serde_json::Value =
        serde_json::from_slice(&fs::read(review.join("cab/result.json"))?)?;
    assert_eq!(data["delay_frames"], 0);
    assert!(data["independent_esr"].as_f64().unwrap() < 1e-5);
    assert!(review.join("preset.json").exists());
    Ok(())
}

// Independent Fourier-domain reference for a path whose delay is not a
// whole number of samples. Do not use the production interpolator here.
fn fractional_cable(data: &mut [f32], advance: f32) {
    use rustfft::{num_complex::Complex32, FftPlanner};
    use std::f32::consts::TAU;

    let mut planner = FftPlanner::new();
    let n = data.len();
    let mut spectrum: Vec<_> = data.iter().map(|&v| Complex32::new(v, 0.)).collect();
    planner.plan_fft_forward(n).process(&mut spectrum);
    for (i, v) in spectrum.iter_mut().enumerate() {
        let bin = if i < n / 2 {
            i as f32
        } else {
            i as f32 - n as f32
        };
        *v *= Complex32::from_polar(1., TAU * advance * bin / n as f32);
    }
    planner.plan_fft_inverse(n).process(&mut spectrum);
    for (v, z) in data.iter_mut().zip(spectrum) {
        *v = z.re / n as f32;
    }
}

#[test]
fn fractional_transport_is_fixed_across_independent_probes_and_stages() -> Result<()> {
    let temp = tempfile::tempdir()?;
    let root = temp.path().join("fractional");
    let link = |data| {
        let mut ret = cable(data)?;
        fractional_cable(&mut ret, 0.158);
        Ok(ret)
    };
    take::record(&root, "bypass", route(), link)?;
    let (cal, _) = calibration(&root)?;
    assert!((cal.fractional_frames + 0.158).abs() < 0.002);
    assert!((cal.gain + 0.5).abs() < 0.0001);
    for test in cal.tests {
        assert!(test.raw.correlation.abs() < 0.999);
        assert!(test.aligned.correlation < -0.99999);
    }
    // A bypassed stage must still be rejected after fractional correction.
    let err = take::record(&root, "drive", route(), link).unwrap_err();
    assert!(err.to_string().contains("direct copy"), "{err}");
    assert!(!root.join("drive").exists());
    // Either segment would pass if it were allowed to refit its own delay.
    let bad = temp.path().join("refit");
    let changed = take::record(&bad, "bypass", route(), |send| {
        let mut ret = cable(send)?;
        let (a, b) = ret.split_at_mut(3 * RATE);
        fractional_cable(a, 0.15);
        fractional_cable(b, -0.15);
        Ok(ret)
    });
    assert!(changed.unwrap_err().to_string().contains("mismatch"));
    assert!(!bad.exists());
    Ok(())
}

#[test]
fn single_stream_requires_explicit_stages_and_matching_closing_bypass() -> Result<()> {
    let temp = tempfile::tempdir()?;
    let root = temp.path().join("continuous");
    let mut lengths = Vec::new();
    live::run(
        &root,
        route(),
        &b"amp\nbypass\nunknown\ncab\nverify\namp\n"[..],
        |data| {
            lengths.push(data.len() / RATE);
            match lengths.len() {
                2 | 3 => cabinet(data),
                _ => cable(data),
            }
        },
    )?;
    assert_eq!(lengths, [6, 3, 14, 6]);
    check_closing(&root, &calibration(&root)?.0)?;
    status(&root)?;
    let bad = temp.path().join("bad-clock");
    let mut count = 0;
    let err = live::run(&bad, route(), &b"bypass\nverify\n"[..], |data| {
        count += 1;
        let mut y = cable(data)?;
        if count > 1 {
            y.rotate_right(3);
        }
        Ok(y)
    })
    .unwrap_err();
    assert!(err.to_string().contains("changed"));
    assert!(check_closing(&bad, &calibration(&bad)?.0).is_err());
    assert!(plan(&bad, &root, None, true)
        .unwrap_err()
        .to_string()
        .contains("closing bypass"));
    let lost = temp.path().join("lost");
    let mut count = 0;
    let err = live::run(&lost, route(), &b"bypass\ndrive\namp\n"[..], |data| {
        count += 1;
        if count > 1 {
            return Err("Stream stopped".into());
        }
        cable(data)
    })
    .unwrap_err();
    assert!(err.to_string().contains("Stream stopped"));
    assert_eq!(count, 2);
    Ok(())
}

#[test]
fn simulated_pedalboard_on_measured_usb_path() -> Result<()> {
    use rifflumen::{preset, Format, Rack};
    let temp = tempfile::tempdir()?;
    let root = temp.path().join("board");
    let rig = preset::factory(4);
    let mut failures = Vec::new();
    for (stage, slots) in [
        ("bypass", 0..0),
        ("drive", 2..3),
        ("amp", 3..4),
        ("cab", 4..5),
        ("chain", 2..5),
    ] {
        let mut board = preset::Preset::empty(stage);
        board.lanes[0] = rig.lanes[0][slots].to_vec();
        let sent = take::record(&root, stage, route(), |x| {
            let mut rack = Rack::prepare(
                &board,
                Format {
                    rate: 48000,
                    size: 128,
                },
            )?;
            let mut wet: Vec<_> = x.iter().map(|v| [*v * 0.25; 2]).collect();
            for block in wet.as_chunks_mut::<128>().0 {
                rack.process(block);
            }
            let mut y: Vec<_> = wet.iter().map(|v| v[0] * 0.64343).collect();
            y.rotate_right(865);
            Ok(timing::shift(&y, 0.158))
        });
        if let Err(e) = sent {
            failures.push(format!("{stage} {e}"));
        }
    }
    assert!(failures.is_empty(), "{failures:?}");
    let complete = temp.path().join("complete");
    archive::save(
        &complete,
        Origin::Device,
        RATE as u32,
        &stimulus(719, 3, 0),
        &stimulus(227, 3, 1),
    )?;
    plan(&root, &complete, None, false)?;
    let data: serde_json::Value = serde_json::from_slice(&fs::read(root.join("plan.json"))?)?;
    assert_eq!(data["serial_fit"], "chain/fit");
    assert_eq!(data["serial_check"], "chain/check");
    assert_ne!(data["captures"]["serial_fit"], data["captures"]["serial"]);
    Ok(())
}
