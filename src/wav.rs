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
pub(crate) fn samples<R: std::io::Read>(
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
