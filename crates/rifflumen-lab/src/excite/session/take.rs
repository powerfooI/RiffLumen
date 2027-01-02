use super::{
    archive, calibration, fs, timing, BypassTest, Calibration, Measurement, Origin, Path, Record,
    Result, Route, RATE, STAGES,
};
use crate::excite::{analyze, analyze_windows, check_level, padded};
use rifflumen::Frame;

pub(super) fn bypass(dry: &[Frame], data: &[f32], fixed: Option<f32>) -> Result<(BypassTest, f32)> {
    let (raw, wet) = analyze(dry, data, None)?;
    let offset = fixed.unwrap_or_else(|| timing::estimate(dry, &wet));
    let (aligned, _) = analyze(dry, &timing::shift(data, offset), None)?;
    let bound = if raw.noise_dbfs <= rifflumen::tone_match::power_db(0.) {
        ">= "
    } else {
        ""
    };
    eprintln!(
        "Bypass    {} {offset:+.3} frames    raw correlation {:.6}    aligned correlation {:.6}    gain {:.5}    SNR {bound}{:.1} dB",
        raw.latency_frames, raw.correlation, aligned.correlation, aligned.coherent_gain, raw.snr_db
    );
    Ok((BypassTest { raw, aligned }, offset))
}

pub(super) fn calibrate(
    route: Route,
    mut exchange: impl FnMut(Vec<f32>) -> Result<Vec<f32>>,
) -> Result<Calibration> {
    // A stream restart can change the transport delay by a few frames.
    // Use one bounded send with independent seeds and silence around each.
    let a = timing::probe(43571, 2, 0, false);
    let b = timing::probe(91309, 2, 0, false);
    let mut send = padded(&a);
    let split = send.len();
    send.extend(padded(&b));
    let received = exchange(send)?;
    if received.len() != split * 2 {
        return Err("Incomplete bypass return".into());
    }
    let (first, offset) = bypass(&a, &received[..split], None)?;
    first.validate()?;
    let (second, _) = bypass(&b, &received[split..], Some(offset))?;
    second.validate()?;
    let a = first.aligned.coherent_gain;
    let b = second.aligned.coherent_gain;
    if first.raw.latency_frames != second.raw.latency_frames || (a / b - 1.).abs() > 0.01 {
        return Err("Bypass latency, gain or polarity changed between passes".into());
    }
    Ok(Calibration {
        route,
        rate: RATE,
        delay: first.raw.latency_frames,
        fractional_frames: offset,
        gain: (a + b) * 0.5,
        tests: [first, second],
    })
}

fn validate(m: &Measurement, pilot: &Measurement, cab: bool) -> Result<()> {
    // The bypass is the only timing anchor. Never realign the validation
    // take to improve its score, or truncate the front of a cabinet IR.
    let tolerance = if cab { 1 } else { 4 };
    if m.latency_frames.abs_diff(pilot.latency_frames) > tolerance
        || m.drift_frames.unsigned_abs() > tolerance
        || m.correlation.signum() != pilot.correlation.signum()
    {
        return Err(format!("Stage latency or polarity changed | lag {} vs {} | drift {} | correlation {:.4} vs {:.4}", m.latency_frames,pilot.latency_frames,m.drift_frames,m.correlation,pilot.correlation).into());
    }
    if m.correlation.abs() >= 0.9999 {
        return Err(
            "Return looks like a direct copy. Enable only the intended effect and check the return"
                .into(),
        );
    }
    Ok(())
}

fn stage(
    dir: &Path,
    name: &str,
    cal: Calibration,
    fingerprint: String,
    mut exchange: impl FnMut(Vec<f32>) -> Result<Vec<f32>>,
) -> Result<Record> {
    let cab = name == "cab";
    let seed: u32 = match name {
        "drive" => 314159,
        "amp" => 271828,
        "cab" => 161803,
        "chain" => 141421,
        _ => return Err("Unknown stage".into()),
    };
    let probe = |role: u32, seconds| timing::probe(seed + role, seconds, role as usize, !cab);
    let measure =
        |dry: &[Frame], raw: &[f32], delay| check_level(analyze_windows(dry, raw, delay, true)?);
    let capture = |dry: &[Frame], raw: &[f32]| -> Result<_> {
        let original = measure(dry, raw, Some(cal.delay))?;
        if cal.fractional_frames == 0. {
            return Ok(original);
        }
        // A time correction must never hide a raw dropout, drift or direct copy.
        validate(&original.0, &original.0, cab)?;
        measure(
            dry,
            &timing::shift(raw, cal.fractional_frames),
            Some(cal.delay),
        )
    };
    let pilot_dry = probe(0, 2);
    let (pilot, _) = capture(&pilot_dry, &exchange(padded(&pilot_dry))?)?;
    eprintln!(
        "{name} pilot | lag {} | drift {} | peak {:.2} dBFS | correlation {:.5} | SNR {:.1} dB",
        pilot.latency_frames,
        pilot.drift_frames,
        20. * pilot.peak.log10(),
        pilot.correlation,
        pilot.snr_db
    );
    validate(&pilot, &pilot, cab)?;
    let send_gain = (0.5 * cal.gain.abs().min(1.) / pilot.peak).min(1.);
    // Keep both takes on the same clock in a single stream. Each has its
    // own quiet lead-in and tail, so residual effects fail the noise gate.
    let mut fit = probe(1, 8);
    let mut check = probe(2, 4);
    for x in fit.iter_mut().chain(&mut check).flatten() {
        *x *= send_gain;
    }
    let mut data = padded(&fit);
    let split = data.len();
    data.extend(padded(&check));
    let expected = data.len();
    let received = exchange(data)?;
    if received.len() != expected {
        return Err("Incomplete stage return".into());
    }
    let save = |role: &str, dry: &[Frame], raw: &[f32]| -> Result<_> {
        let (report, mut wet) = capture(dry, raw)?;
        validate(&report, &pilot, cab)?;
        // Express every stage in the same bypass-referenced units. Otherwise
        // the assembled rig would apply the USB return trim three times.
        for x in wet.iter_mut().flatten() {
            *x /= cal.gain;
        }
        let path = dir.join(role);
        archive::save(&path, Origin::Device, RATE as u32, dry, &wet)?;
        Ok((report, archive::load(&path)?.meta.sha256))
    };
    let (fit, fit_sha256) = save("fit", &fit, &received[..split])?;
    let (check, check_sha256) = save("check", &check, &received[split..])?;
    Ok(Record {
        stage: name.into(),
        calibration_sha256: fingerprint,
        fit_sha256,
        check_sha256,
        send_gain,
        pilot,
        fit,
        check,
    })
}

pub(super) fn record(
    root: &Path,
    name: &str,
    route: Route,
    exchange: impl FnMut(Vec<f32>) -> Result<Vec<f32>>,
) -> Result<()> {
    if route.send < 3 || route.send > route.outputs || !(1..=route.inputs).contains(&route.receive)
    {
        return Err("Invalid dedicated send or return".into());
    }
    let bypass = name == "bypass";
    if !bypass && name != "chain" && !STAGES.contains(&name) {
        return Err("Unknown stage".into());
    }
    let dest = if bypass {
        root.to_owned()
    } else {
        root.join(name)
    };
    if dest.is_symlink() || dest.try_exists()? {
        return Err(format!("Capture already exists at {}", dest.display()).into());
    }
    // Publish the complete directory in one rename. A failed validation can
    // be retried without deleting earlier stages or leaving usable fragments.
    let mut staging = tempfile::Builder::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        staging.permissions(fs::Permissions::from_mode(0o700));
    }
    let temp = staging
        .prefix(".take-")
        .tempdir_in(dest.parent().ok_or("Missing parent")?)?;
    if bypass {
        let cal = calibrate(route, exchange)?;
        serde_json::to_writer_pretty(fs::File::create_new(temp.path().join("bypass.json"))?, &cal)?;
    } else {
        let (cal, fingerprint) = calibration(root)?;
        if cal.route != route {
            return Err(
                "The interface or channel layout differs from the bypass calibration".into(),
            );
        }
        let data = stage(temp.path(), name, cal, fingerprint, exchange)?;
        serde_json::to_writer_pretty(
            fs::File::create_new(temp.path().join("capture.json"))?,
            &data,
        )?;
    }
    fs::rename(temp.path(), dest)?;
    Ok(())
}
