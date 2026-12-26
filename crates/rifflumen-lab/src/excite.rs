//! Bounded non-musical identification signals with two independent seeds.
use rifflumen::{Frame, Result};
use rifflumen_lab::archive::{self, Origin};
use std::path::Path;

const RATE: usize = 48000;
pub(crate) fn signal(test: bool) -> Vec<Frame> {
    let mut seed = if test { 72931u32 } else { 19073u32 };
    let mut lp = 0f32;
    let mut slow = 0f32;
    let mut out = vec![];
    for i in 0..(if test { 4 } else { 8 }) * RATE {
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        let len = RATE / 4;
        let pos = i % len;
        let gain = [0.35, 0.95, 0.18, 0.6, 1., 0.25, 0.75][(i / len + usize::from(test)) % 7];
        lp += 0.18 * ((seed as i32 as f32 / i32::MAX as f32) - lp);
        slow += 0.013 * (lp - slow);
        let fade = pos.min(len - 1 - pos).min(240) as f32 / 240.;
        out.push([0.025 * gain * fade * (lp - slow).clamp(-1., 1.); 2]);
    }
    out
}

use rifflumen::tone_match::{align, power, power_db};
use serde::Serialize;
use std::fs;

#[derive(Serialize)]
struct Measurement {
    latency_frames: usize,
    drift_frames: isize,
    correlation: f32,
    noise_dbfs: f32,
    peak: f32,
    snr_db: f32,
}

fn measure(source: &[Frame], returned: &[f32]) -> Result<(Measurement, Vec<Frame>)> {
    let pad = RATE / 2;
    if returned.len() != source.len() + 2 * pad
        || returned.iter().any(|v| !v.is_finite() || v.abs() >= 0.98)
    {
        return Err("Incomplete or overloaded reamp return".into());
    }
    let received: Vec<_> = returned.iter().map(|&x| [x; 2]).collect();
    let mut padded = vec![[0.; 2]; received.len()];
    padded[pad..pad + source.len()].copy_from_slice(source);
    let mid = padded.len() / 2;
    let (lag, correlation) = align(&padded[..mid], &received[..mid], RATE);
    let (lag2, correlation2) = align(&padded[mid..], &received[mid..], RATE);
    if !(0..=(RATE / 4) as isize).contains(&lag)
        || !correlation.is_finite()
        || !correlation2.is_finite()
        || correlation.abs() < 0.2
        || correlation2.abs() < 0.2
        || correlation.signum() != correlation2.signum()
        || lag2.abs_diff(lag) > 8
    {
        return Err("Inconsistent reamp path. Check the send, return and clock".into());
    }
    let start = pad + lag as usize;
    let wet = &received[start..start + source.len()];
    let rms = |s: &[Frame]| power_db(s.iter().copied().map(power).sum::<f64>() / s.len() as f64);
    let noise_dbfs = rms(&received[RATE / 8..pad - 128]);
    let snr_db = rms(wet) - noise_dbfs;
    let peak = wet.iter().map(|x| x[0].abs()).fold(0., f32::max);
    if snr_db < 24. || peak < 0.001 {
        return Err("Return too quiet or noisy".into());
    }
    // A silently dropped block corrupts sample alignment even if the
    // overall correlation remains strong.
    if wet
        .as_chunks::<{ RATE / 20 }>()
        .0
        .iter()
        .any(|s| rms(s) < -95.)
    {
        return Err("Missing samples in active probe".into());
    }
    Ok((
        Measurement {
            latency_frames: lag as usize,
            drift_frames: lag2 - lag,
            correlation,
            noise_dbfs,
            peak,
            snr_db,
        },
        wet.to_vec(),
    ))
}

fn acquire(
    out: &Path,
    simulate: bool,
    mut exchange: impl FnMut(Vec<f32>) -> Result<Vec<f32>>,
) -> Result<()> {
    archive::create_dir(out)?;
    let mut gain = 1f32;
    let mut reports = vec![];
    for (i, name) in ["pilot", "fit", "check"].iter().enumerate() {
        let mut dry = signal(i == 2);
        if i == 0 {
            dry.truncate(2 * RATE);
        }
        for x in dry.iter_mut().flatten() {
            *x *= gain
        }
        let mut send = vec![0.; dry.len() + RATE];
        for (v, x) in send[RATE / 2..].iter_mut().zip(&dry) {
            *v = x[0]
        }
        let (report, wet) = measure(&dry, &exchange(send)?)?;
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
            "simulated":simulate,"rate":RATE,"send_gain":gain,"pilot":reports[0],"fit":reports[1],"check":reports[2]
        }),
    )?;
    let mut board = rifflumen::preset::Preset::empty("Linear control");
    board.input_db = 20;
    rifflumen::library::save(&board, &out.join("linear.json"), false)
}

pub fn demo(out: &Path) -> Result<()> {
    acquire(out, true, |mut send| {
        send.rotate_right(173);
        Ok(send.into_iter().map(|x| 0.12 * (x * 100.).tanh()).collect())
    })
}

#[cfg(feature = "reference")]
pub fn device(args: &[String]) -> Result<()> {
    use rifflumen::audio::{devices, reamp, Endpoint};
    use std::sync::atomic::AtomicBool;
    let [device, send, receive, out, arm] = args else {
        return Err(crate::HELP.into());
    };
    if arm != "--arm-isolated-send" {
        return Err(crate::HELP.into());
    }
    let ch = |s: &str| {
        s.parse::<usize>()
            .ok()
            .and_then(|n| n.checked_sub(1))
            .ok_or("Use one-based channel numbers")
    };
    let route = (ch(receive)?, ch(send)?);
    let find = |all: Vec<Endpoint>| -> Result<Endpoint> {
        let mut selected = all.into_iter().filter(|e| e.name == *device);
        let ep = selected.next().ok_or("No matching interface")?;
        if selected.next().is_some() {
            return Err("Ambiguous interface name".into());
        }
        Ok(ep)
    };
    let (inputs, outputs) = devices()?;
    let input = find(inputs)?;
    let output = find(outputs)?;
    let cancel = AtomicBool::new(false);
    acquire(out.as_ref(), false, |data| {
        reamp::exchange(&input, &output, route, data, &cancel)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn delayed_inverted_return_and_faults() -> Result<()> {
        let short = signal(false);
        let source = &short[..RATE * 2];
        let mut y = vec![0.; RATE * 3];
        let start = RATE / 2 + 321;
        for (x, frame) in y[start..].iter_mut().zip(source) {
            *x = -0.75 * frame[0]
        }
        let (info, wet) = measure(source, &y)?;
        assert_eq!(info.latency_frames, 321);
        assert_eq!(wet[523][0], -0.75 * source[523][0]);
        let mut drift = y.clone();
        drift[RATE * 3 / 2..].rotate_right(65);
        assert!(measure(source, &drift).is_err());
        y[start + 4000] = 1.;
        assert!(measure(source, &y).is_err());
        y.fill(0.);
        assert!(measure(source, &y).is_err());
        Ok(())
    }
    #[test]
    fn noisy_input_cannot_trigger_an_auto_boost() {
        let tmp = tempfile::tempdir().unwrap();
        let mut calls = 0;
        assert!(acquire(&tmp.path().join("invalid"), true, |signal| {
            calls += 1;
            Ok(vec![0.2; signal.len()])
        })
        .is_err());
        assert_eq!(calls, 1);
        assert!(!tmp.path().join("invalid/fit").exists());
    }
}
