//! Run an isolated local trainer. The Python process sees only the fit pair.
//! Keep the independent test recording on the Rust side of this boundary.
pub(crate) mod modules;
use crate::verify;
use rifflumen::{tone_match, Format, Frame, Rack, Result};
use rifflumen_lab::archive::{self, Pair};
use std::{
    fs,
    io::{BufWriter, Write},
    path::Path,
    process::{Command, Stdio},
};

const WORKER: &str = include_str!("worker.py");

// Reamp runs can apply different gain reductions to the exact same sweep.
// An inverted or scaled copy is still the same input, even with a new hash.
fn scaled_copy(x: &[Frame], y: &[Frame]) -> bool {
    if x.len() != y.len() {
        return false;
    }
    let (mut xx, mut yy, mut xy) = (0., 0., 0.);
    for (a, b) in x.iter().zip(y) {
        let (a, b) = (f64::from(a[0]), f64::from(b[0]));
        xx += a * a;
        yy += b * b;
        xy += a * b;
    }
    xx * yy > 0. && xy * xy >= 0.999999 * xx * yy
}

// Re-exporting a take with a different lead-in or duration must not turn
// it into independent material. Match active quarter-second passages at
// local peaks, using a few samples to skip unrelated peaks cheaply.
fn same_probe(x: &[Frame], y: &[Frame], rate: usize) -> bool {
    if scaled_copy(x, y) {
        return true;
    }
    fn passages(data: &[Frame], half: usize) -> Vec<&[Frame]> {
        data.chunks_exact(half)
            .enumerate()
            .filter_map(|(i, chunk)| {
                let (j, peak) = chunk
                    .iter()
                    .enumerate()
                    .max_by(|a, b| a.1[0].abs().total_cmp(&b.1[0].abs()))?;
                let pos = i * half + j;
                if peak[0].abs() < 1e-4 || pos < half {
                    return None;
                }
                data.get(pos - half..pos + half)
            })
            .collect()
    }
    let half = rate / 8;
    let a = passages(x, half);
    let b = passages(y, half);
    a.iter().any(|p| {
        b.iter().any(|q| {
            let ratio = p[half][0] / q[half][0];
            [half / 2, half - 5, half + 7, half + half / 2]
                .iter()
                .all(|&i| (p[i][0] - q[i][0] * ratio).abs() < p[half][0].abs() * 0.001)
                && scaled_copy(p, q)
        })
    })
}

fn separate(a: &Pair, b: &Pair) -> Result<()> {
    if a.meta.rate != b.meta.rate {
        return Err("Use the same rate for both captures".into());
    }
    if a.meta.sha256 == b.meta.sha256
        || same_probe(&a.dry, &b.dry, a.meta.rate as usize)
        || a.target == b.target
    {
        return Err("Choose an independent validation performance".into());
    }
    Ok(())
}

// A loud sustained note can put the highest peak a whole period away.
// Require a majority of the active training windows to agree on the delay.
fn estimate_delay(dry: &[Frame], wet: &[Frame], rate: usize) -> Result<isize> {
    let mut peaks: Vec<_> = dry
        .chunks_exact(rate)
        .zip(wet.chunks_exact(rate))
        .map(|(x, y)| tone_match::align(x, y, rate))
        .filter(|(_, c)| c.is_finite() && c.abs() >= 0.1)
        .map(|(k, _)| k)
        .collect();
    peaks.sort_unstable();
    if let Some(&center) = peaks.get(peaks.len() / 2) {
        let votes = peaks
            .iter()
            .filter(|k| k.abs_diff(center) <= rate / 4000)
            .count();
        if votes * 2 > peaks.len() {
            return Ok(center);
        }
    }
    Err("Uncertain DI alignment. Check routing or specify measured --delay".into())
}

fn inputs(pair: &Pair, delay: Option<isize>) -> Result<(isize, Vec<Frame>)> {
    let rate = pair.meta.rate as usize;
    let split = pair.dry.len() * 4 / 5;
    let mono: Vec<_> = pair.target[..split].iter().map(|s| [s[0]; 2]).collect();
    let lag = match delay {
        Some(k) => k,
        None => estimate_delay(&pair.dry[..split], &mono, rate)?,
    };
    if lag.unsigned_abs() > rate / 2 {
        return Err("Latency exceeds half a second".into());
    }
    let mut data = Vec::with_capacity(pair.dry.len() - lag.unsigned_abs());
    for (di, wet) in pair.dry[lag.min(0).unsigned_abs()..]
        .iter()
        .zip(&pair.target[lag.max(0) as usize..])
    {
        if di[0] != di[1] {
            return Err("This trainer requires a mono DI".into());
        }
        // A NAM block is mono. Use the specified left return, never a sum
        // that could cancel an inverted stereo channel.
        data.push([di[0], wet[0]]);
    }
    let (train, valid) = data.split_at(data.len() * 4 / 5);
    for clip in [train, valid] {
        if (0..2).any(|c| clip.iter().all(|s| s[c].abs() < 0.001)) {
            return Err(
                "Need active DI and wet audio in both training and validation windows".into(),
            );
        }
    }
    Ok((lag, data))
}

// The software baseline has its own group delay. Establish the common
// listening timeline on the fit take, never on the independent performance.
fn review_anchor(fit: &Pair, board: &rifflumen::preset::Preset) -> Result<isize> {
    let rate = fit.meta.rate as usize;
    let n = (fit.dry.len() * 4 / 5).min(5 * rate);
    let mut render = fit.dry[..n].to_vec();
    let mut rack = Rack::prepare(
        board,
        Format {
            rate: fit.meta.rate,
            size: 128,
        },
    )?;
    render.resize(n.next_multiple_of(128), [0.; 2]);
    for block in render.as_chunks_mut::<128>().0 {
        rack.process(block);
    }
    let (offset, corr) = tone_match::align(&render[..n], &fit.target[..n], rate);
    if !corr.is_finite() || corr.abs() < 0.1 {
        return Err("Cannot align the original rig to the training capture".into());
    }
    Ok(offset)
}

struct SerialFit {
    driven: Vec<Frame>,
    ir: Vec<f32>,
}

fn python(
    executable: &Path,
    out: &Path,
    rate: u32,
    epochs: usize,
    data: Vec<Frame>,
    serial: Option<SerialFit>,
) -> Result<()> {
    let mut proc = Command::new(executable)
        .args([
            "-I",
            "-u",
            "-c",
            WORKER,
            &epochs.to_string(),
            &rate.to_string(),
            &data.len().to_string(),
            &serial.as_ref().map_or(0, |s| s.ir.len()).to_string(),
        ])
        .env("MPLBACKEND", "Agg")
        .env("HF_HUB_OFFLINE", "1")
        .current_dir(out)
        .stdin(Stdio::piped())
        .spawn()?;
    let sent = (|| -> std::io::Result<()> {
        let mut w = BufWriter::new(proc.stdin.take().unwrap());
        for v in data.into_iter().flatten() {
            w.write_all(&v.to_le_bytes())?;
        }
        if let Some(serial) = serial {
            for v in serial
                .ir
                .into_iter()
                .chain(serial.driven.into_iter().flatten())
            {
                w.write_all(&v.to_le_bytes())?;
            }
        }
        w.flush()
    })();
    let status = proc.wait()?;
    if !status.success() {
        return Err(
            "Local NAM worker failed. Use a Python environment with neural-amp-modeler==0.13.0"
                .into(),
        );
    }
    sent?;
    Ok(())
}

fn parity(out: &Path, rate: u32) -> Result<f32> {
    let raw = fs::read(out.join("parity.bin"))?;
    if raw.len() != 4096 * 8 {
        return Err("Incomplete export check".into());
    }
    let samples: Vec<_> = raw
        .as_chunks::<4>()
        .0
        .iter()
        .map(|b| f32::from_le_bytes(*b))
        .collect();
    let mut data: Vec<_> = samples
        .as_chunks::<2>()
        .0
        .iter()
        .map(|s| [s[0]; 2])
        .collect();
    let board = verify::board(out, "model.nam")?;
    let mut rack = Rack::prepare(&board, Format { rate, size: 128 })?;
    for chunk in data.as_chunks_mut::<128>().0 {
        rack.process(chunk);
    }
    let mut error = 0f32;
    for (frame, expected) in data.iter().zip(samples.as_chunks::<2>().0.iter()) {
        if frame.iter().any(|x| !x.is_finite()) || !expected[1].is_finite() {
            return Err("Non-finite output during export verification".into());
        }
        error = error.max((frame[0] - expected[1]).abs());
    }
    if error > 0.0001 {
        return Err(format!("Rust/Python NAM mismatch: {error}").into());
    }
    Ok(error)
}

fn render(board: &rifflumen::preset::Preset, rate: u32, dry: &[Frame]) -> Result<Vec<Frame>> {
    let format = Format { rate, size: 128 };
    let mut rack = Rack::prepare(board, format)?;
    let mut actual = dry.to_vec();
    actual.resize(actual.len().next_multiple_of(format.size), [0.; 2]);
    for block in actual.chunks_exact_mut(format.size) {
        rack.process(block)
    }
    actual.truncate(dry.len());
    Ok(actual)
}

// Error-to-signal energy on the held-out performance. Do not refit
// gain, polarity, or latency against these samples.
fn external_esr(pair: &Pair, board: &rifflumen::preset::Preset, lag: isize) -> Result<f64> {
    let actual = render(board, pair.meta.rate, &pair.dry)?;
    let mut residual = 0f64;
    let mut energy = 0f64;
    for (x, y) in actual[lag.min(0).unsigned_abs()..pair.dry.len()]
        .iter()
        .zip(&pair.target[lag.max(0) as usize..])
    {
        residual += f64::from(x[0] - y[0]).powi(2);
        energy += f64::from(y[0]).powi(2);
    }
    if !residual.is_finite() || energy < 1e-8 {
        return Err("Invalid independent validation output".into());
    }
    Ok(residual / energy)
}

pub fn run(args: &[String]) -> Result<()> {
    let [train, test, original, dir, options @ ..] = args else {
        return Err(crate::HELP.into());
    };
    let mut opts = options.iter();
    let (mut delay, mut executable, mut epochs, mut listen) = (None, None, 28usize, false);
    while let Some(key) = opts.next() {
        match key.as_str() {
            "--python" => executable = Some(opts.next().ok_or(crate::HELP)?),
            "--epochs" => epochs = opts.next().ok_or(crate::HELP)?.parse()?,
            "--delay" => delay = Some(opts.next().ok_or(crate::HELP)?.parse()?),
            "--listen" => listen = true,
            _ => return Err(crate::HELP.into()),
        }
    }
    let interpreter = Path::new(executable.ok_or("Specify --python /path/to/venv/bin/python")?);
    if !interpreter.is_absolute() || !interpreter.is_file() || !(1..=500).contains(&epochs) {
        return Err("Use an absolute Python path and 1–500 epochs".into());
    }
    let fit = archive::load(train.as_ref())?;
    let check = archive::load(test.as_ref())?;
    separate(&fit, &check)?;
    let original = if original.ends_with(".json") || original.ends_with(".nam") {
        Path::new(original)
            .canonicalize()?
            .to_str()
            .ok_or("Expected UTF-8 path")?
            .to_owned()
    } else {
        original.clone()
    };
    let anchor = review_anchor(&fit, &verify::board(Path::new("."), &original)?)?;
    let (lag, payload) = inputs(&fit, delay)?;
    let root = Path::new(dir);
    archive::create_dir(root)?;
    let stage = root.join("work");
    archive::create_dir(&stage)?;
    python(interpreter, &stage, fit.meta.rate, epochs, payload, None)?;
    let max_error = parity(&stage, fit.meta.rate)?;
    let mut details: serde_json::Value =
        serde_json::from_slice(&fs::read(stage.join("training.json"))?)?;
    details["max_export_error"] = max_error.into();
    details["latency_frames"] = lag.into();
    details["review_offset_frames"] = anchor.into();
    details["independent_esr"] =
        external_esr(&check, &verify::board(&stage, "model.nam")?, lag)?.into();
    details["train_sha256"] = fit.meta.sha256.into();
    details["test_sha256"] = check.meta.sha256.into();
    details["return_channel"] = "left".into();
    let bank = root.join("evaluation.json");
    serde_json::to_writer_pretty(
        fs::File::create_new(&bank)?,
        &serde_json::json!([{
            "id":"Independent performance","pair":Path::new(test).canonicalize()?,
            "original":original,"candidate":"work/model.nam","offset_frames":anchor
        }]),
    )?;
    let opts = if listen {
        vec!["--listen".into()]
    } else {
        vec![]
    };
    verify::run(&bank, &root.join("review"), &opts)?;
    let report: serde_json::Value =
        serde_json::from_slice(&fs::read(root.join("review/report.json"))?)?;
    details["regression_flags"] = report["rows"]["Independent performance"]["changes"].clone();
    serde_json::to_writer_pretty(fs::File::create_new(root.join("result.json"))?, &details)?;
    println!("Rust export check | max error {max_error:.8} | experimental model only");
    if details["regression_flags"]
        .as_array()
        .is_none_or(|v| !v.is_empty())
        || details["independent_esr"].as_f64().is_none_or(|v| v >= 1.)
    {
        return Err("Independent validation failed. Model kept only for analysis".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn trimmed_shifted_and_partially_reused_probes_are_not_independent() {
        let fit = crate::excite::signal(false);
        let mut check = crate::excite::signal(true);
        assert!(!same_probe(&fit, &check, 48000));
        let mut excerpt = fit[5019..110321].to_vec();
        excerpt.iter_mut().flatten().for_each(|x| *x *= -0.37);
        assert!(same_probe(&fit, &excerpt, 48000));
        check[30373..30373 + 48000].copy_from_slice(&excerpt[..48000]);
        assert!(same_probe(&check, &fit, 48000));
        assert!(same_probe(
            &fit,
            &crate::excite::dynamic_signal(false),
            48000
        ));
        check[30373..30373 + 48000].fill([0.; 2]);
        assert!(!same_probe(&fit, &check, 48000));
    }
    #[test]
    fn delay_vote_rejects_ambiguous_and_ignores_one_loud_outlier() -> Result<()> {
        let x = crate::excite::signal(true);
        let mut y = x.clone();
        for (i, part) in y.as_chunks_mut::<48000>().0.iter_mut().enumerate() {
            part.rotate_right(if i == 1 { 511 } else { 39 });
            if i == 1 {
                for v in part.iter_mut().flatten() {
                    *v *= 10.;
                }
            }
        }
        assert_eq!(estimate_delay(&x, &y, 48000)?, 39);
        assert!(estimate_delay(&x[..96000], &y[..96000], 48000).is_err());
        Ok(())
    }
    #[test]
    fn no_training_on_review_and_no_silent_validation() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let dir = tmp.path().join("capture");
        let dry = crate::excite::signal(true);
        let mut wet = dry.clone();
        wet.rotate_right(39);
        archive::save(&dir, archive::Origin::Synthetic, 48000, &dry, &wet)?;
        let mut p = archive::load(&dir)?;
        assert!(separate(&p, &p).is_err());
        assert_eq!(inputs(&p, None)?.0, 39);
        assert!(inputs(&p, Some(isize::MIN)).is_err());
        p.target[145000..].fill([0.; 2]);
        assert!(inputs(&p, Some(39)).is_err());
        Ok(())
    }
}
