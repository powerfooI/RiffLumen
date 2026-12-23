//! Bounded-memory WAV export. Float files intentionally retain headroom.
use crate::{Frame, Rack, Result};
use hound::{SampleFormat, WavReader, WavSpec, WavWriter};
use std::{fs::File, io::BufWriter, path::Path};

pub(crate) fn float_spec(rate: u32, channels: u16) -> WavSpec {
    WavSpec {
        channels,
        sample_rate: rate,
        bits_per_sample: 32,
        sample_format: SampleFormat::Float,
    }
}
pub fn samples<R: std::io::Read>(
    wav: &mut WavReader<R>,
) -> Box<dyn Iterator<Item = hound::Result<f32>> + '_> {
    let spec = wav.spec();
    match spec.sample_format {
        SampleFormat::Float => Box::new(wav.samples::<f32>()),
        SampleFormat::Int => {
            let scale = 2_f32.powi(spec.bits_per_sample as i32 - 1);
            Box::new(
                wav.samples::<i32>()
                    .map(move |v| v.map(|s| s as f32 / scale)),
            )
        }
    }
}
pub fn render(mut rack: Rack, input: &Path, output: &Path, gain: f32, stereo: bool) -> Result<f32> {
    let format = rack.format();
    let mut wav = WavReader::open(input)?;
    let spec = wav.spec();
    if spec.sample_rate != format.rate || !matches!(spec.channels, 1 | 2) || wav.len() == 0 {
        return Err(format!("Expected mono/stereo WAV at {} Hz", format.rate).into());
    }
    let frames = wav.duration() as usize;
    let total = frames + rack.tail();
    let mut src = samples(&mut wav);
    let mut next = || -> Result<f32> {
        let sample = src.next().ok_or("Truncated WAV")??;
        if !sample.is_finite() {
            return Err("Non-finite input".into());
        }
        Ok(sample)
    };
    let mut block: Vec<Frame> = vec![[0.; 2]; format.size];
    let out = BufWriter::new(File::create_new(output)?);
    let write = move || -> Result<f32> {
        let mut file = WavWriter::new(out, float_spec(format.rate, if stereo { 2 } else { 1 }))?;
        let mut peak = 0_f32;
        for offset in (0..total).step_by(format.size) {
            let valid = frames.saturating_sub(offset).min(format.size);
            for frame in &mut block[..valid] {
                let l = next()?;
                *frame = [l, if spec.channels == 2 { next()? } else { l }];
            }
            block[valid..].fill([0.; 2]);
            rack.process_valid(&mut block, valid);
            for &[l, r] in &block[..format.size.min(total - offset)] {
                let pair = if stereo { [l, r] } else { [(l + r) * 0.5, 0.] };
                for &v in &pair[..if stereo { 2 } else { 1 }] {
                    let sample = v * gain;
                    if !sample.is_finite() {
                        return Err("Non-finite model output".into());
                    }
                    peak = peak.max(sample.abs());
                    file.write_sample(sample)?;
                }
            }
        }
        file.finalize()?;
        Ok(peak)
    };
    let result = write();
    if result.is_err() {
        let _ = std::fs::remove_file(output);
    }
    result
}

/// Read a short, bounded clip for offline analysis. Durations are in milliseconds.
pub fn read_clip(path: &Path, min_ms: u32, max_ms: u32) -> Result<(u32, Vec<Frame>)> {
    let mut file = WavReader::open(path)?;
    let spec = file.spec();
    let rate = spec.sample_rate;
    let max_ms = max_ms.min(60_000);
    let duration = u64::from(file.duration()) * 1000;
    if !(32000..=192000).contains(&rate)
        || !(1..=2).contains(&spec.channels)
        || duration == 0
        || !(u64::from(min_ms) * u64::from(rate)..=u64::from(max_ms) * u64::from(rate))
            .contains(&duration)
    {
        return Err(crate::Diagnostic::ClipFormat(min_ms, max_ms).into());
    }
    let frames = file.duration() as usize;
    let mut data = Vec::with_capacity(frames);
    let mut stream = samples(&mut file);
    let mut next = || -> Result<f32> {
        let v = stream.next().ok_or("Truncated WAV")??;
        if !v.is_finite() || v.abs() > 1e6 {
            return Err("Invalid WAV amplitude".into());
        }
        Ok(v)
    };
    for _ in 0..frames {
        let x = next()?;
        data.push([x, if spec.channels == 2 { next()? } else { x }]);
    }
    Ok((rate, data))
}
