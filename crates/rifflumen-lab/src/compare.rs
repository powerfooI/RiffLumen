use crate::{
    analysis::{self, Metrics},
    report, write_wave,
};
use rifflumen::{wav, Frame, Result};
use serde::Serialize;
use std::{fs, path::Path};

#[derive(Serialize)]
pub struct Comparison {
    pub rate: u32,
    pub frames: usize,
    pub offset_frames: isize,
    pub auto_offset_frames: isize,
    pub auto_correlation: f32,
    pub correlation: f32,
    pub files: [String; 2],
    pub tone_hz: Option<f32>,
    pub reference: Metrics,
    pub candidate: Metrics,
    pub playback_db: [f32; 2],
}

pub(crate) fn read(path: &Path) -> Result<(u32, Vec<Frame>)> {
    read_bounded(path, false)
}

pub(crate) fn read_bounded(path: &Path, ir: bool) -> Result<(u32, Vec<Frame>)> {
    let mut file = hound::WavReader::open(path)?;
    let spec = file.spec();
    let rate = spec.sample_rate;
    if !(32000..=192000).contains(&rate)
        || !(1..=2).contains(&spec.channels)
        || !(if ir { 1 } else { rate / 10 }..=rate * if ir { 10 } else { 60 })
            .contains(&file.duration())
    {
        return Err(if ir {
            "Expected a nonempty mono/stereo IR up to ten seconds at 32–192 kHz"
        } else {
            "Expected 0.1–60 s mono or stereo WAV at 32–192 kHz"
        }
        .into());
    }
    let frames = file.duration() as usize;
    let mut data = Vec::with_capacity(frames);
    let mut stream = wav::samples(&mut file);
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

pub fn run(a: &Path, b: &Path, out: &Path, options: &[String]) -> Result<()> {
    let files = [a, b].map(|p| {
        p.file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned()
    });
    let (rate, a) = read(a)?;
    let (other, b) = read(b)?;
    if rate != other {
        return Err("Sample rates differ. Render both files at the same rate.".into());
    }
    let mut tone_hz = None;
    let mut offset = None;
    for pair in options.chunks(2) {
        match pair {
            [key, value] if key == "--tone" => tone_hz = Some(value.parse::<f32>()?),
            [key, value] if key == "--offset" => offset = Some(value.parse::<isize>()?),
            _ => return Err(crate::HELP.into()),
        }
    }
    if tone_hz.is_some_and(|f| !(20.0..rate as f32 * 0.25).contains(&f)) {
        return Err("Use 20 Hz up to a quarter of the sample rate".into());
    }
    let (auto_offset_frames, auto_correlation) = analysis::align(&a, &b, rate as usize);
    let offset_frames = offset.unwrap_or(auto_offset_frames);
    let a = a
        .get(offset_frames.saturating_neg().max(0) as usize..)
        .unwrap_or_default();
    let b = b.get(offset_frames.max(0) as usize..).unwrap_or_default();
    let frames = a.len().min(b.len());
    if frames < rate as usize / 10 || (tone_hz.is_some() && frames < rate as usize) {
        return Err("Insufficient overlap for analysis".into());
    }
    let (a, b) = (&a[..frames], &b[..frames]);
    let reference = analysis::measure(a, rate, tone_hz);
    let candidate = analysis::measure(b, rate, tone_hz);
    if reference.peak_dbfs <= -120. || candidate.peak_dbfs <= -120. {
        return Err("Silent input or no signal in overlapping portion".into());
    }
    let (la, lb) = reference
        .lufs
        .zip(candidate.lufs)
        .unwrap_or((reference.rms_dbfs, candidate.rms_dbfs));
    let target = la
        .min(lb)
        .min(la - reference.peak_dbfs - 1.)
        .min(lb - candidate.peak_dbfs - 1.);
    let playback_db = [target - la, target - lb];
    // Evaluate the chosen offset over the actual common interval. The
    // automatic peak is measured on a shorter window and may be overridden.
    let mut dot = 0.;
    let mut aa = 0.;
    let mut bb = 0.;
    for (&x, &y) in a.as_flattened().iter().zip(b.as_flattened()) {
        let (x, y) = (f64::from(x), f64::from(y));
        dot += x * y;
        aa += x * x;
        bb += y * y;
    }
    let correlation = (dot / (aa * bb).sqrt()).clamp(-1., 1.) as f32;
    let result = Comparison {
        files,
        correlation,
        rate,
        frames,
        offset_frames,
        auto_offset_frames,
        auto_correlation,
        tone_hz,
        reference,
        candidate,
        playback_db,
    };
    fs::create_dir(out)?;
    let gains = playback_db.map(rifflumen::dsp::db);
    let matched = |side: usize, i: usize| {
        let gain = gains[side];
        let fade = (i.min(frames - 1 - i) as f32 / (rate as f32 * 0.005)).min(1.);
        [a, b][side][i].map(|v| v * gain * fade)
    };
    let preview = |side| (0..frames).map(move |i| matched(side, i));
    write_wave(&out.join("a.wav"), preview(0), rate)?;
    write_wave(&out.join("b.wav"), preview(1), rate)?;
    write_wave(
        &out.join("ab.wav"),
        preview(0)
            .chain(std::iter::repeat_n([0.; 2], rate as usize / 2))
            .chain(preview(1)),
        rate,
    )?;
    report::save(out, &result, report::comparison(&result))?;
    println!(
        "Offset {offset_frames} frames, aligned correlation {correlation:+.3}. Open {}",
        out.join("index.html").display()
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn aligned_preview_matches_without_boosting_or_overwriting() {
        let root = tempfile::tempdir().unwrap();
        let a = root.path().join("a.wav");
        let b = root.path().join("b.wav");
        let out = root.path().join("report");
        let input = rifflumen::practice::loudness::reference(48000);
        write_wave(&a, input.iter().map(|x| [*x; 2]), 48000).unwrap();
        write_wave(
            &b,
            std::iter::repeat_n([0.; 2], 97).chain(input.iter().map(|x| [x * 0.5; 2])),
            48000,
        )
        .unwrap();
        run(&a, &b, &out, &[]).unwrap();
        let (_, x) = read(&out.join("a.wav")).unwrap();
        let (_, y) = read(&out.join("b.wav")).unwrap();
        let json: serde_json::Value =
            serde_json::from_slice(&fs::read(out.join("report.json")).unwrap()).unwrap();
        assert_eq!(json["offset_frames"], 97);
        assert!(json["correlation"].as_f64().unwrap() > 0.999);
        assert_eq!(x.len(), input.len());
        assert!(x.iter().zip(y).all(|(a, b)| (a[0] - b[0]).abs() < 0.0001));
        assert!(run(&a, &b, &out, &[]).is_err());
        assert!(run(&a, &b, &out, &["--offset".into(), isize::MIN.to_string()]).is_err());
    }
}
