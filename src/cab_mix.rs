//! Offline, stereo, diagonal IR mixing. No disk access or mixing in the callback.
use crate::{cabinet, wav, Frame, Result};
use serde::{Deserialize, Serialize};
use std::{
    io::{Seek, Write},
    path::PathBuf,
};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Mic {
    pub file: Option<PathBuf>,
    pub db: i16,
    pub pan: i16,
    pub delay: i16,
    pub invert: bool,
    pub mute: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Mix {
    pub mics: [Mic; 2],
    pub blend: i16,
    pub align: bool,
    pub solo: Option<usize>,
}

impl Default for Mix {
    fn default() -> Self {
        Self {
            mics: Default::default(),
            blend: 50,
            align: false,
            solo: None,
        }
    }
}

fn peak(data: &[Vec<f32>]) -> usize {
    (0..data[0].len())
        .max_by(|&a, &b| {
            let amp = |i: usize| data.iter().map(|ch| ch[i].abs()).fold(0., f32::max);
            amp(a).total_cmp(&amp(b)).then(b.cmp(&a))
        })
        .unwrap_or(0)
}

impl Mix {
    pub fn render(&self, rate: u32) -> Result<Vec<Frame>> {
        if !(32_000..=192_000).contains(&rate) || !(0..=100).contains(&self.blend) {
            return Err("Invalid IR format or blend".into());
        }
        let mut sources = vec![];
        let mut latest = 0;
        for (i, m) in self.mics.iter().enumerate() {
            let share = if let Some(solo) = self.solo {
                if solo != i {
                    continue;
                }
                100
            } else if m.mute {
                0
            } else if i == 0 {
                100 - self.blend
            } else {
                self.blend
            };
            if share == 0 {
                continue;
            }
            if !(-48..=12).contains(&m.db)
                || !(-100..=100).contains(&m.pan)
                || !(0..=2048).contains(&m.delay)
            {
                return Err("Invalid microphone setting".into());
            }
            let ir = cabinet::impulse(
                m.file
                    .as_deref()
                    .ok_or("Choose an IR for each active channel")?,
                rate,
                0,
                false,
            )?;
            let start = if self.align { peak(&ir) } else { 0 };
            latest = latest.max(start);
            let level =
                10f32.powf(m.db as f32 / 20.) * share as f32 * if m.invert { -0.01 } else { 0.01 };
            let pan = f32::from(m.pan) * 0.01;
            sources.push((
                ir,
                [level * (1. - pan.max(0.)), level * (1. + pan.min(0.))],
                m.delay as usize,
                start,
            ));
        }
        let mut result = Vec::<Frame>::new();
        for (ir, gain, delay, start) in sources {
            let offset = latest - start + delay;
            let len = offset + ir[0].len();
            if len > 2 * rate as usize {
                return Err("IR including delay exceeds two seconds".into());
            }
            result.resize(result.len().max(len), [0.; 2]);
            for (i, sample) in result[offset..len].iter_mut().enumerate() {
                for ch in 0..2 {
                    sample[ch] += ir[ch.min(ir.len() - 1)][i] * gain[ch];
                }
            }
        }
        if !result.as_flattened().iter().all(|v| v.is_finite())
            || !result.as_flattened().iter().any(|v| v.abs() > 1e-10)
        {
            return Err("IR mix is silent or invalid. Check mute and polarity.".into());
        }
        Ok(result)
    }

    pub fn write(&self, output: impl Write + Seek, rate: u32) -> Result<()> {
        let data = self.render(rate)?;
        let mut w = hound::WavWriter::new(output, wav::float_spec(rate, 2))?;
        for &s in data.as_flattened() {
            w.write_sample(s)?;
        }
        w.finalize()?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn pair() -> Result<(tempfile::TempDir, Mix)> {
        let dir = tempfile::tempdir()?;
        let mut mix = Mix::default();
        for (i, m) in mix.mics.iter_mut().enumerate() {
            let path = dir.path().join(format!("{i}.wav"));
            let mut w = hound::WavWriter::create(&path, wav::float_spec(48000, 1))?;
            for j in 0..4 {
                w.write_sample(if i == j { 1f32 } else { 0. })?;
            }
            w.finalize()?;
            m.file = Some(path);
        }
        Ok((dir, mix))
    }
    #[test]
    fn mix_align_balance_and_cancel() -> Result<()> {
        let (_dir, mut mix) = pair()?;
        assert_eq!(mix.render(48000)?[..2], [[0.5; 2], [0.5; 2]]);
        mix.align = true;
        assert_eq!(mix.render(48000)?[1], [1.; 2]);
        mix.mics[1].invert = true;
        assert!(mix.render(48000).is_err());
        mix.mics[0].pan = -100;
        mix.mics[1].pan = 100;
        assert_eq!(mix.render(48000)?[1], [0.5, -0.5]);
        mix.mics[1].delay = 3;
        assert_eq!(mix.render(48000)?[4], [0., -0.5]);
        mix.mics[1].mute = true;
        assert_eq!(mix.render(48000)?[0], [0.5, 0.]);
        mix.solo = Some(1);
        assert_eq!(mix.render(48000)?[4], [0., -1.]);
        Ok(())
    }
    #[test]
    fn mixed_wav_reloads_and_preserves_stereo() -> Result<()> {
        let (dir, mut mix) = pair()?;
        mix.mics[1].pan = 100;
        mix.blend = 80;
        for rate in [44100, 48000, 96000] {
            let dest = dir.path().join(format!("{rate}.wav"));
            mix.write(std::fs::File::create(&dest)?, rate)?;
            let mut reload = Mix::default();
            reload.mics[0].file = Some(dest);
            reload.blend = 0;
            assert_eq!(reload.render(rate)?, mix.render(rate)?);
        }
        Ok(())
    }
}
