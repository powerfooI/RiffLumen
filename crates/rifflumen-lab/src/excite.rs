//! Bounded non-musical identification signals for offline checks and isolated sends.
pub(crate) mod session;
use rifflumen::{Frame, Result};
use rifflumen_lab::archive::{self, Origin};
use std::path::Path;

const RATE: usize = 48000;
pub(crate) fn signal(test: bool) -> Vec<Frame> {
    if test {
        stimulus(72931, 4, 1)
    } else {
        stimulus(19073, 8, 0)
    }
}

pub(crate) fn stimulus(mut seed: u32, seconds: usize, level_offset: usize) -> Vec<Frame> {
    let mut lp = 0f32;
    let mut slow = 0f32;
    let mut out = Vec::with_capacity(seconds * RATE);
    for i in 0..seconds * RATE {
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        let len = RATE / 4;
        let pos = i % len;
        let gain = [0.35, 0.95, 0.18, 0.6, 1., 0.25, 0.75][(i / len + level_offset) % 7];
        lp += 0.18 * ((seed as i32 as f32 / i32::MAX as f32) - lp);
        slow += 0.013 * (lp - slow);
        let fade = pos.min(len - 1 - pos).min(240) as f32 / 240.;
        out.push([0.025 * gain * fade * (lp - slow).clamp(-1., 1.); 2]);
    }
    out
}

// Noise alone rarely reaches the clipping knee. Alternate broadband
// sections with bounded, amplitude-stepped sweeps to exercise compression.
// The separate test sweep runs backwards with a different level sequence.
pub(crate) fn dynamic_signal(test: bool) -> Vec<Frame> {
    let mut data = signal(test);
    sweep(&mut data, test);
    data
}

fn sweep(data: &mut [Frame], test: bool) {
    let mut phase = 0f64;
    for (i, x) in data.iter_mut().enumerate() {
        let pos = i % RATE;
        let t = pos as f64 / RATE as f64;
        let sweep = if test { 1. - t } else { t };
        phase += std::f64::consts::TAU * 55. * 45_f64.powf(sweep) / RATE as f64;
        if (i / RATE).is_multiple_of(2) {
            continue;
        }
        let length = RATE / 8;
        let j = pos % length;
        let ramp = j.min(length - 1 - j).min(96) as f32 / 96.;
        let level =
            [0.22, 0.82, 0.12, 0.53, 0.98, 0.33, 0.69][(i / length + usize::from(test) * 3) % 7];
        let tone = 0.025 * ramp * level * phase.sin() as f32;
        *x = [tone * 0.8 + x[0] * 0.2; 2];
    }
}

use rifflumen::tone_match::{align, power, power_db};
use serde::Serialize;
use std::fs;

#[derive(Serialize, serde::Deserialize, Debug)]
struct Measurement {
    latency_frames: usize,
    removed_frames: usize,
    drift_frames: isize,
    correlation: f32,
    coherent_gain: f32,
    noise_dbfs: f32,
    peak: f32,
    snr_db: f32,
}

const MIN_PEAK: f32 = 0.001;

fn measure(
    source: &[Frame],
    returned: &[f32],
    transport: Option<usize>,
) -> Result<(Measurement, Vec<Frame>)> {
    check_level(analyze(source, returned, transport)?)
}

fn check_level(pair: (Measurement, Vec<Frame>)) -> Result<(Measurement, Vec<Frame>)> {
    let m = &pair.0;
    if m.snr_db < 24. || m.peak < MIN_PEAK {
        return Err(format!("Return too quiet or noisy    peak {:.1} dBFS    SNR {:.1} dB    correlation {:.5}    gain {:.5} ({:.1} dB)    initial lag {} frames    final lag {} frames",
            power_db(f64::from(m.peak).powi(2)), m.snr_db, m.correlation, m.coherent_gain,
            power_db(f64::from(m.coherent_gain).powi(2)), m.latency_frames,
            m.latency_frames as isize + m.drift_frames).into());
    }
    Ok(pair)
}

// Keep diagnostics available below the recording floor. Only the callers
// that enforce the stage or bypass limits may consume a returned signal.
fn analyze(
    source: &[Frame],
    returned: &[f32],
    transport: Option<usize>,
) -> Result<(Measurement, Vec<Frame>)> {
    analyze_windows(source, returned, transport, false)
}

fn analyze_windows(
    source: &[Frame],
    returned: &[f32],
    transport: Option<usize>,
    anchors: bool,
) -> Result<(Measurement, Vec<Frame>)> {
    let pad = RATE / 2;
    if returned.len() != source.len() + 2 * pad
        || returned.iter().any(|v| !v.is_finite() || v.abs() >= 0.98)
    {
        return Err("Incomplete or overloaded reamp return".into());
    }
    let peak = returned.iter().map(|v| v.abs()).fold(0., f32::max);
    if peak == 0. {
        return Err("Silent return. Check the patch input source and USB recording route".into());
    }
    let received: Vec<_> = returned.iter().map(|&x| [x; 2]).collect();
    let ((lag, correlation), (lag2, correlation2)) = if anchors {
        // The test signal has broadband ends. Check the clock there, with
        // the previously measured bypass as the sole transport reference.
        let base = transport.ok_or("Missing bypass timing")?;
        if base > RATE / 4 || source.len() < RATE {
            return Err("Invalid timing reference".into());
        }
        let anchor = |i: usize| {
            let start = pad + base + i;
            let (lag, corr) = align(&source[i..i + pad], &received[start..start + pad], RATE);
            (lag + base as isize, corr)
        };
        (anchor(0), anchor(source.len() - pad))
    } else {
        let mut padded = vec![[0.; 2]; received.len()];
        padded[pad..pad + source.len()].copy_from_slice(source);
        let mid = padded.len() / 2;
        (
            align(&padded[..mid], &received[..mid], RATE),
            align(&padded[mid..], &received[mid..], RATE),
        )
    };
    if !(0..=(RATE / 4) as isize).contains(&lag)
        || !correlation.is_finite()
        || !correlation2.is_finite()
        || correlation.abs() < 0.2
        || correlation2.abs() < 0.2
        || correlation.signum() != correlation2.signum()
        || lag2.abs_diff(lag) > 8
    {
        let reason = if correlation.abs().min(correlation2.abs()) < 0.2 {
            "Return does not match the probe. Check patch input and USB return"
        } else if correlation.signum() != correlation2.signum() {
            "Return polarity changed"
        } else {
            "Unstable or out-of-range transport latency"
        };
        return Err(format!(
            "{reason}    peak {:.1} dBFS    initial correlation {correlation:.4}    final correlation {correlation2:.4}    initial lag {lag} frames    final lag {lag2} frames",
            power_db(f64::from(peak).powi(2))
        ).into());
    }
    // The correlation peak of a cabinet is later than its first tap.
    // A separately measured bypass delay keeps early taps and phase intact.
    let removed_frames = transport.unwrap_or(lag as usize);
    if removed_frames > lag as usize || lag as usize - removed_frames > RATE / 25 {
        return Err(
            "Bypass delay inconsistent with the return. Check the transport latency".into(),
        );
    }
    let start = pad + removed_frames;
    let wet = &received[start..start + source.len()];
    let rms = |s: &[Frame]| power_db(s.iter().copied().map(power).sum::<f64>() / s.len() as f64);
    let noise_dbfs = rms(&received[RATE / 8..pad - 128]);
    let snr_db = rms(wet) - noise_dbfs;
    let peak = wet.iter().map(|x| x[0].abs()).fold(0., f32::max);
    // The two half-windows deliberately exclude samples across their split.
    // Measure coherence once more with the complete aligned return. Otherwise
    // a longer cable delay can make a straight-through return look processed.
    let aligned = &received[pad + lag as usize..][..source.len()];
    let (mut xx, mut xy, mut yy) = (0., 0., 0.);
    for (x, y) in source.iter().zip(aligned) {
        let (x, y) = (f64::from(x[0]), f64::from(y[0]));
        xx += x * x;
        xy += x * y;
        yy += y * y;
    }
    let correlation = (xy / (xx * yy).sqrt()) as f32;
    if !correlation.is_finite() {
        return Err("No correlated return signal".into());
    }
    let coherent_gain = (xy / xx) as f32;
    // A silently dropped block corrupts sample alignment even if the
    // overall correlation remains strong.
    if missing_block(wet)
        || (peak >= MIN_PEAK
            && wet
                .as_chunks::<{ RATE / 20 }>()
                .0
                .iter()
                .any(|s| rms(s) < -95.))
    {
        return Err("Missing samples in active probe".into());
    }
    Ok((
        Measurement {
            latency_frames: lag as usize,
            removed_frames,
            drift_frames: lag2 - lag,
            correlation,
            coherent_gain,
            noise_dbfs,
            peak,
            snr_db,
        },
        wet.to_vec(),
    ))
}

// A zeroed hardware block can fall across two analysis windows. Allow the
// natural leading delay of the effect and the taper at the very end.
fn missing_block(wet: &[Frame]) -> bool {
    let mut zeros = 0;
    wet.iter()
        .skip(RATE / 25)
        .take(wet.len().saturating_sub(RATE / 25 + 240))
        .any(|x| {
            zeros = if x[0] == 0. { zeros + 1 } else { 0 };
            zeros >= 128
        })
}

fn padded(dry: &[Frame]) -> Vec<f32> {
    let mut send = vec![0.; dry.len() + RATE];
    for (v, x) in send[RATE / 2..].iter_mut().zip(dry) {
        *v = x[0];
    }
    send
}

fn acquire(
    out: &Path,
    simulate: bool,
    transport: Option<usize>,
    dynamic: bool,
    mut exchange: impl FnMut(Vec<f32>) -> Result<Vec<f32>>,
) -> Result<()> {
    archive::create_dir(out)?;
    let mut gain = 1f32;
    let mut reports = vec![];
    for (i, name) in ["pilot", "fit", "check"].iter().enumerate() {
        let mut dry = if dynamic {
            dynamic_signal(i == 2)
        } else {
            signal(i == 2)
        };
        if i == 0 {
            dry.truncate(2 * RATE);
        }
        for x in dry.iter_mut().flatten() {
            *x *= gain
        }
        let (report, wet) = measure(&dry, &exchange(padded(&dry))?, transport)?;
        eprintln!(
            "{name} | {} frames | SNR {:.1} dB | peak {:.1} dBFS",
            report.latency_frames,
            report.snr_db,
            20. * report.peak.log10()
        );
        if i == 0 {
            // Attenuate if needed. A silent or unconnected path can never
            // trigger an automatic increase in send level.
            gain = (0.5 / report.peak).min(1.);
        } else {
            let origin = if simulate {
                Origin::Synthetic
            } else {
                Origin::Device
            };
            archive::save(&out.join(name), origin, RATE as u32, &dry, &wet)?;
        }
        reports.push(report);
    }
    serde_json::to_writer_pretty(
        fs::File::create_new(out.join("capture.json"))?,
        &serde_json::json!({
            "simulated":simulate,"dynamic_probe":dynamic,"rate":RATE,"send_gain":gain,"pilot":reports[0],"fit":reports[1],"check":reports[2]
        }),
    )?;
    let mut board = rifflumen::preset::Preset::empty("Linear control");
    board.input_db = 20;
    rifflumen::library::save(&board, &out.join("linear.json"), false)
}

pub fn demo(out: &Path) -> Result<()> {
    acquire(out, true, None, false, |mut send| {
        send.rotate_right(173);
        Ok(send.into_iter().map(|x| 0.12 * (x * 100.).tanh()).collect())
    })
}

#[cfg(feature = "reference")]
pub fn device(args: &[String]) -> Result<()> {
    use rifflumen::audio::reamp;
    use std::sync::atomic::AtomicBool;
    let [device, send, receive, out, arm, options @ ..] = args else {
        return Err(crate::HELP.into());
    };
    if arm != "--arm-isolated-send" {
        return Err(crate::HELP.into());
    }
    let (mut transport, mut dynamic) = (None, false);
    let mut opts = options.iter();
    while let Some(key) = opts.next() {
        match key.as_str() {
            "--transport-frames" if transport.is_none() => {
                transport = Some(opts.next().ok_or(crate::HELP)?.parse::<usize>()?)
            }
            "--dynamic-probe" if !dynamic => dynamic = true,
            _ => return Err(crate::HELP.into()),
        }
    }
    if transport.is_some_and(|k| k > RATE / 4) {
        return Err("Transport latency must be at most 250 ms".into());
    }
    let (input, output, route) = endpoints(device, send, receive)?;
    let cancel = AtomicBool::new(false);
    acquire(out.as_ref(), false, transport, dynamic, |data| {
        reamp::exchange(&input, &output, route, data, &cancel)
    })
}

#[cfg(feature = "reference")]
use rifflumen::audio::Endpoint;

#[cfg(feature = "reference")]
fn endpoints(
    device: &str,
    send: &str,
    receive: &str,
) -> Result<(Endpoint, Endpoint, (usize, usize))> {
    use rifflumen::audio::{devices, reamp};
    let ch = |s: &str| {
        s.parse::<usize>()
            .ok()
            .and_then(|n| n.checked_sub(1))
            .ok_or("Use one-based channel numbers")
    };
    let route = (ch(receive)?, ch(send)?);
    let find = |all: Vec<Endpoint>| -> Result<Endpoint> {
        let mut selected = all.into_iter().filter(|e| e.name == device);
        let ep = selected.next().ok_or("No matching interface")?;
        if selected.next().is_some() {
            return Err("Ambiguous interface name".into());
        }
        Ok(ep)
    };
    let (inputs, outputs) = devices()?;
    let input = find(inputs)?;
    let output = find(outputs)?;
    reamp::validate_route(&input, &output, route)?;
    Ok((input, output, route))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn attenuated_return_remains_diagnosable_but_cannot_be_trained() {
        let dry = stimulus(91309, 2, 0);
        let mut wet = padded(&dry);
        wet.rotate_right(862);
        wet.iter_mut().for_each(|x| *x *= 0.01233);
        let err = measure(&dry, &wet, None).unwrap_err().to_string();
        assert!(err.contains("too quiet"));
        assert!(err.contains("initial lag 862 frames"));
        assert!(err.contains("final lag 862 frames"));
        assert!(err.contains("-38.2 dB"));
        assert!(err.contains("correlation 1.00000"));
    }
    #[test]
    fn delayed_inverted_return_and_faults() -> Result<()> {
        let short = signal(false);
        let source = &short[..RATE * 2];
        let mut y = vec![0.; RATE * 3];
        let start = RATE / 2 + 321;
        for (x, frame) in y[start..].iter_mut().zip(source) {
            *x = -0.75 * frame[0]
        }
        let (info, wet) = measure(source, &y, None)?;
        assert_eq!(info.latency_frames, 321);
        assert_eq!(wet[523][0], -0.75 * source[523][0]);
        let (info, preserved) = measure(source, &y, Some(300))?;
        assert_eq!(info.removed_frames, 300);
        assert_eq!(preserved[544], wet[523]);
        assert!(measure(source, &y, Some(322)).is_err());
        let mut drift = y.clone();
        drift[RATE * 3 / 2..].rotate_right(65);
        assert!(measure(source, &drift, None).is_err());
        y[start + 4000] = 1.;
        assert!(measure(source, &y, None).is_err());
        y.fill(0.);
        assert!(measure(source, &y, None).is_err());
        Ok(())
    }
    #[test]
    fn dynamic_probe_is_bounded_and_reproducible_through_a_simulated_route() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let dir = tmp.path().join("dynamic");
        acquire(&dir, true, Some(125), true, |mut x| {
            assert!(x.iter().all(|v| v.abs() <= 0.025));
            x.rotate_right(125);
            Ok(x.into_iter().map(|v| (v * 60.).tanh() * 0.3).collect())
        })?;
        let pair = archive::load(&dir.join("fit"))?;
        assert_eq!(pair.dry, dynamic_signal(false));
        assert!(pair.dry != signal(false));
        assert_eq!(archive::load(&dir.join("check"))?.dry, dynamic_signal(true));
        Ok(())
    }

    #[test]
    fn noisy_input_cannot_trigger_an_auto_boost() {
        let tmp = tempfile::tempdir().unwrap();
        let mut calls = 0;
        assert!(
            acquire(&tmp.path().join("invalid"), true, None, false, |signal| {
                calls += 1;
                Ok(vec![0.2; signal.len()])
            })
            .is_err()
        );
        assert_eq!(calls, 1);
        assert!(!tmp.path().join("invalid/fit").exists());
    }
}
