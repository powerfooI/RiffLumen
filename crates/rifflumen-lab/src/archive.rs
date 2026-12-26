//! Explicit, local-only reference pairs. The manifest is written last so an
//! interrupted take is never mistaken for a usable reference.
use rifflumen::{wav, Format, Frame, Result};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{fs, io::BufWriter, path::Path};

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum Origin {
    Device,
    Imported,
    Synthetic,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct Manifest {
    version: u8,
    pub origin: Origin,
    pub rate: u32,
    pub frames: usize,
    pub sha256: String,
}
pub struct Pair {
    pub meta: Manifest,
    pub dry: Vec<Frame>,
    pub target: Vec<Frame>,
}

pub fn create_dir(path: &Path) -> Result<()> {
    let mut dir = fs::DirBuilder::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        dir.mode(0o700);
    }
    dir.create(path)?;
    Ok(())
}

pub fn write(path: &Path, rate: u32, signal: &[Frame]) -> Result<()> {
    write_samples(path, rate, 2, signal.as_flattened())
}

pub fn write_ir(path: &Path, rate: u32, taps: &[f32]) -> Result<()> {
    // Store one filter so the runtime can convolve both channels in one FFT.
    write_samples(path, rate, 1, taps)
}

fn write_samples(path: &Path, rate: u32, channels: u16, samples: &[f32]) -> Result<()> {
    let spec = hound::WavSpec {
        channels,
        sample_rate: rate,
        bits_per_sample: 32,
        sample_format: hound::SampleFormat::Float,
    };
    let mut f = hound::WavWriter::new(BufWriter::new(fs::File::create_new(path)?), spec)?;
    for &x in samples {
        f.write_sample(x)?;
    }
    f.finalize()?;
    Ok(())
}

fn identify(rate: u32, dry: &[Frame], wet: &[Frame]) -> Result<String> {
    Format { rate, size: 128 }.validate()?;
    if dry.len() != wet.len() || !(2 * rate as usize..=30 * rate as usize).contains(&dry.len()) {
        return Err("Expected synchronized 2–30 s signals of equal length".into());
    }
    let mut hash = Sha256::new();
    hash.update(rate.to_le_bytes());
    for data in [dry, wet] {
        let mut peak = 0f32;
        for &x in data.as_flattened() {
            if !x.is_finite() || x.abs() >= 0.9999 {
                return Err("Clipped or invalid reference pair".into());
            }
            peak = peak.max(x.abs());
            hash.update(x.to_le_bytes());
        }
        if peak < 0.001 {
            return Err("Reference pair too quiet".into());
        }
    }
    Ok(format!("{:x}", hash.finalize()))
}

pub fn save(dir: &Path, origin: Origin, rate: u32, dry: &[Frame], target: &[Frame]) -> Result<()> {
    let meta = Manifest {
        version: 1,
        origin,
        rate,
        frames: dry.len(),
        sha256: identify(rate, dry, target)?,
    };
    create_dir(dir)?;
    let result = (|| -> Result<()> {
        write(&dir.join("di.wav"), rate, dry)?;
        write(&dir.join("reference.wav"), rate, target)?;
        serde_json::to_writer_pretty(fs::File::create_new(dir.join("pair.json"))?, &meta)?;
        Ok(())
    })();
    if result.is_err() {
        for name in ["di.wav", "reference.wav", "pair.json"] {
            let _ = fs::remove_file(dir.join(name));
        }
        let _ = fs::remove_dir(dir);
    }
    result
}

pub fn read_files(di: &Path, wet: &Path) -> Result<(u32, Vec<Frame>, Vec<Frame>)> {
    let (rate, dry) = wav::read_clip(di, 2000, 30000)?;
    let (other, target) = wav::read_clip(wet, 2000, 30000)?;
    if rate != other {
        return Err("Reference sample rate mismatch".into());
    }
    Ok((rate, dry, target))
}

pub fn load(dir: &Path) -> Result<Pair> {
    let meta: Manifest = serde_json::from_reader(fs::File::open(dir.join("pair.json"))?)?;
    let (rate, dry, target) = read_files(&dir.join("di.wav"), &dir.join("reference.wav"))?;
    if meta.version != 1
        || meta.rate != rate
        || meta.frames != dry.len()
        || meta.sha256 != identify(rate, &dry, &target)?
    {
        return Err("Reference manifest does not match this audio pair".into());
    }
    Ok(Pair { meta, dry, target })
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn immutable_pair_with_exact_frames_and_rate() -> Result<()> {
        let root = tempfile::tempdir()?;
        let out = root.path().join("session");
        let dry = vec![[0.003; 2]; 96000];
        let wet = vec![[0.25, -0.3]; 96000];
        assert!(save(&out, Origin::Synthetic, 48000, &dry, &wet[1..]).is_err());
        assert!(save(&out, Origin::Synthetic, 48000, &dry, &vec![[1., 0.]; 96000]).is_err());
        assert!(!out.exists());
        save(&out, Origin::Synthetic, 48000, &dry, &wet)?;
        assert!(save(&out, Origin::Synthetic, 48000, &dry, &dry).is_err());
        assert_eq!(load(&out)?.target, wet);
        fs::copy(out.join("di.wav"), out.join("reference.wav"))?;
        assert!(load(&out).is_err());
        Ok(())
    }
}
