//! Shared take reader for streaming preview and offline mixing. No file access in the device callback.
use crate::{wav::float_spec, Frame, Result};
use hound::WavReader;
use std::{
    fs::File,
    io::{BufReader, BufWriter},
    path::{Path, PathBuf},
};

#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Mixdown {
    /// Percentages of the captured signal. Silence is a valid mix setting.
    pub levels: [u16; 4],
    pub mute: [bool; 4],
    pub solo: [bool; 4],
    /// Positive values advance the instrument relative to the backing.
    pub offset_ms: f32,
}
impl Default for Mixdown {
    fn default() -> Self {
        Self {
            levels: [100; 4],
            mute: [true, false, false, true],
            solo: [false; 4],
            offset_ms: 0.,
        }
    }
}
pub fn wet_path(dry: &Path) -> Result<PathBuf> {
    let stem = dry
        .file_name()
        .and_then(|s| s.to_str())
        .and_then(|s| s.strip_suffix("-dry.wav"))
        .ok_or("Select a dry/wet recording pair")?;
    Ok(dry.with_file_name(format!("{stem}-wet.wav")))
}
mod live;
mod reamp;
pub use live::{Faders, LiveMix};
pub use reamp::{reamp, Version};

type Reader = WavReader<BufReader<File>>;
// Check the last declared frame before starting playback. Otherwise a
// truncated tail can sound fine until the read-ahead thread reaches it.
fn check_tail(mut r: Reader) -> Result<Reader> {
    let err = || crate::Diagnostic::DamagedRecording;
    r.seek(r.duration().checked_sub(1).ok_or_else(err)?)?;
    for _ in 0..r.spec().channels {
        if !r
            .samples::<f32>()
            .next()
            .ok_or_else(err)?
            .map_err(|_| err())?
            .is_finite()
        {
            return Err(err().into());
        }
    }
    r.seek(0)?;
    Ok(r)
}

fn open(path: &Path, rate: u32, len: u32, channels: u16) -> Result<Reader> {
    let r = WavReader::open(path)?;
    if r.spec() != float_spec(rate, channels) || r.duration() != len {
        return Err("Take files have different lengths or formats".into());
    }
    check_tail(r)
}

struct Sources {
    di: Reader,
    wet: Reader,
    layers: Option<Reader>,
    rate: u32,
    len: u32,
}
impl Sources {
    fn new(dry: &Path) -> Result<Self> {
        let wet = WavReader::open(wet_path(dry)?)?;
        let rate = wet.spec().sample_rate;
        let len = wet.duration();
        if len == 0 || wet.spec() != float_spec(rate, 2) || !(8000..=192000).contains(&rate) {
            return Err("Invalid recording format or delay".into());
        }
        let wet = check_tail(wet)?;
        let aux = dry.with_extension("rlback");
        let di = open(dry, rate, len, 1)?;
        let layers = if aux.try_exists()? {
            Some(open(&aux, rate, len, 3)?)
        } else {
            None
        };
        Ok(Self {
            di,
            wet,
            layers,
            rate,
            len,
        })
    }
    fn next(&mut self, instrument: bool) -> Result<[f32; 6]> {
        let mut sample = [0.; 6];
        if instrument {
            sample[0] = self.di.samples().next().ok_or("Short dry take")??;
            let mut wet = self.wet.samples();
            for v in &mut sample[1..3] {
                *v = wet.next().ok_or("Short wet take")??;
            }
        }
        if let Some(reader) = &mut self.layers {
            let mut aux = reader.samples();
            for v in &mut sample[3..] {
                *v = aux.next().ok_or("Short guide track")??;
            }
        }
        if !sample.iter().all(|v: &f32| v.is_finite()) {
            return Err(crate::Diagnostic::DamagedRecording.into());
        }
        Ok(sample)
    }
}

impl Mixdown {
    pub fn gain(&self, i: usize) -> f32 {
        if self.mute[i] || (!self.solo[i] && self.solo.iter().any(|&v| v)) {
            0.
        } else {
            self.levels[i].min(200) as f32 / 100.
        }
    }
    /// Returns an owned, disposable directory. The caller publishes it only
    /// after every WAV header has been finalized successfully.
    pub fn render(&self, dry: &Path, folder: &Path, stems: bool) -> Result<tempfile::TempDir> {
        let mut sources = Sources::new(dry)?;
        let (rate, len) = (sources.rate, sources.len);
        let count = if sources.layers.is_some() { 4 } else { 2 };
        if !self.offset_ms.is_finite() || self.offset_ms.abs() > 500. {
            return Err("Invalid recording delay".into());
        }
        let offset = (self.offset_ms * rate as f32 / 1000.).round() as i32;
        if offset.unsigned_abs() >= len {
            return Err("Recording is shorter than the compensation".into());
        }
        if offset > 0 {
            sources.di.seek(offset as u32)?;
            sources.wet.seek(offset as u32)?;
        }
        let gains: [f32; 4] = std::array::from_fn(|i| self.gain(i));
        if !stems && gains[..count].iter().all(|&v| v == 0.) {
            return Err("All mix channels are silent".into());
        }
        std::fs::create_dir_all(folder)?;
        let result = tempfile::Builder::new()
            .prefix("Take-")
            .tempdir_in(folder)?;
        let names = if stems {
            &["Dry", "Wet", "Backing", "Rhythm"][..count]
        } else {
            &["Mix"][..]
        };
        let mut outputs = names
            .iter()
            .map(|name| {
                let f = File::create_new(result.path().join(format!("{name}.wav")))?;
                Ok(hound::WavWriter::new(
                    BufWriter::new(f),
                    float_spec(rate, if *name == "Dry" { 1 } else { 2 }),
                )?)
            })
            .collect::<Result<Vec<_>>>()?;
        let mut peak = 0_f32;
        for n in 0..len {
            let valid = (0..i64::from(len)).contains(&(i64::from(n) + i64::from(offset)));
            let [d, l, r, a, b, c] = sources.next(valid)?;
            let tracks = [[d; 2], [l, r], [a, b], [c; 2]];
            if stems {
                // Individual stems are pre-fader, ready to mix in a DAW.
                for (i, out) in outputs.iter_mut().enumerate() {
                    out.write_sample(tracks[i][0])?;
                    if i != 0 {
                        out.write_sample(tracks[i][1])?;
                    }
                }
            } else {
                let mut pair: Frame = [0.; 2];
                for (signal, g) in tracks.iter().zip(gains) {
                    for (to, x) in pair.iter_mut().zip(signal) {
                        *to += x * g;
                    }
                }
                for sample in pair {
                    if !sample.is_finite() {
                        return Err("Invalid mix level".into());
                    }
                    peak = peak.max(sample.abs());
                    outputs[0].write_sample(sample)?;
                }
            }
        }
        for out in outputs {
            out.finalize()?;
        }
        // Apply a single stereo gain only on overload, never compress the
        // transients or alter individual stems. Keep both passes streaming.
        if peak > 1. {
            let path = result.path().join("Mix.wav");
            let temp = result.path().join("scaled.wav");
            let mut reader = WavReader::open(&path)?;
            let mut writer = hound::WavWriter::create(&temp, reader.spec())?;
            let gain = 0.99 / peak;
            for sample in reader.samples::<f32>() {
                writer.write_sample(sample? * gain)?;
            }
            writer.finalize()?;
            drop(reader);
            std::fs::remove_file(&path)?;
            std::fs::rename(temp, path)?;
        }
        Ok(result)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::practice::record;
    #[test]
    fn live_mix_rejects_a_short_tail_outside_the_prebuffer() -> Result<()> {
        let home = tempfile::tempdir()?;
        let (mut recorder, mut input) = record::pair(8000);
        let take = recorder.start_with_layers(home.path(), true)?;
        let signal = vec![[0.1; 2]; 8000];
        input.send(&signal, &signal, &signal, &signal);
        recorder.stop()?;
        for path in [
            take.dry.with_extension("rlback"),
            take.wet,
            take.dry.clone(),
        ] {
            let bytes = std::fs::read(&path)?;
            std::fs::write(&path, &bytes[..bytes.len() - 1])?;
            assert!(LiveMix::prepare(&take.dry, &Mixdown::default()).is_err());
            std::fs::write(&path, bytes)?;
        }
        Ok(())
    }

    #[test]
    fn stereo_overload_is_scaled_together_and_short_or_invalid_files_fail_cleanly() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let (mut recorder, mut input) = record::pair(48000);
        let take = recorder.start(tmp.path())?;
        input.send(
            &[[0.; 2]; 128],
            &[[0.9, -0.45]; 128],
            &[[0.; 2]; 128],
            &[[0.; 2]; 128],
        );
        recorder.stop()?;
        let mut mix = Mixdown {
            levels: [0, 200, 0, 0],
            offset_ms: -1.,
            ..Default::default()
        };
        let out = mix.render(&take.dry, tmp.path(), false)?;
        let mut reader = WavReader::open(out.path().join("Mix.wav"))?;
        let samples = reader.samples::<f32>().collect::<hound::Result<Vec<_>>>()?;
        assert!(samples[..96].iter().all(|v| *v == 0.));
        assert!((samples[96] - 0.99).abs() < 1e-5);
        assert!((samples[97] + 0.495).abs() < 1e-5);
        mix.offset_ms = 100.;
        assert!(mix.render(&take.dry, tmp.path(), false).is_err());
        mix.offset_ms = 0.;
        std::fs::write(take.dry.with_extension("rlback"), b"incomplete")?;
        assert!(mix.render(&take.dry, tmp.path(), false).is_err());
        assert_eq!(std::fs::read_dir(tmp.path())?.count(), 4);
        Ok(())
    }

    #[test]
    fn layers_are_aligned_and_exports_never_change_originals() -> Result<()> {
        let home = tempfile::tempdir()?;
        let (mut recorder, mut input) = record::pair(8000);
        let take = recorder.start_with_layers(home.path(), true)?;
        let mut wet = [[0.; 2]; 64];
        wet[8] = [0.2, 0.4];
        input.send(&[[0.7; 2]; 64], &wet, &[[0.1, 0.2]; 64], &[[0.3; 2]; 64]);
        assert_eq!(recorder.stop()?, 64);
        let mut mix = Mixdown {
            offset_ms: 1.,
            ..Default::default()
        };
        let first = |settings: &Mixdown| -> Result<Vec<f32>> {
            let files = settings.render(&take.dry, home.path(), false)?;
            let mut reader = WavReader::open(files.path().join("Mix.wav"))?;
            assert_eq!(reader.duration(), 64);
            Ok(reader
                .samples::<f32>()
                .take(4)
                .collect::<hound::Result<_>>()?)
        };
        assert_eq!(first(&mix)?, [0.3, 0.6, 0.1, 0.2]);
        mix.mute[3] = false;
        mix.solo[3] = true;
        mix.levels[3] = 50;
        assert_eq!(first(&mix)?, [0.15; 4]);
        mix.mute[3] = true;
        assert!(first(&mix).is_err());
        let stems = mix.render(&take.dry, home.path(), true)?;
        for name in ["Dry", "Wet", "Backing", "Rhythm"] {
            assert_eq!(
                WavReader::open(stems.path().join(format!("{name}.wav")))?.duration(),
                64
            );
        }
        assert_eq!(
            WavReader::open(take.wet)?
                .samples::<f32>()
                .nth(16)
                .unwrap()?,
            0.2
        );
        Ok(())
    }
}
