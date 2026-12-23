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
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<Placement>,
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

/// Continuous placement on the original synthetic speaker models. Distance
/// introduces propagation time, treble loss and a short reflected path.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Placement {
    pub cabinet: u8,
    pub mic: u8,
    pub position: u8,
    pub cm: u8,
}
impl Default for Placement {
    fn default() -> Self {
        Self {
            cabinet: 2,
            mic: 0,
            position: 30,
            cm: 5,
        }
    }
}
impl Placement {
    pub fn valid(self) -> bool {
        self.cabinet < 3 && self.mic < 4 && self.position <= 100 && self.cm <= 40
    }
    fn impulse(self, rate: u32) -> Result<Vec<f32>> {
        if !self.valid() {
            return Err("Invalid cabinet position".into());
        }
        let profile = [1, 2, 6][self.cabinet as usize];
        let distance = f32::from(self.cm) / 40.;
        let raw = crate::dsp::rig::placed_speaker(
            rate,
            profile,
            self.mic as usize,
            f32::from(self.position) * 0.004,
        );
        let delay = (rate as f32 * distance * 0.4 / 343.).round() as usize;
        let reflection = delay * 2 + (rate as f32 * 0.0007) as usize;
        let mut ir = vec![0.; delay + reflection + raw.len()];
        let mut lp = 0.;
        let pole = (-std::f32::consts::TAU * 5200. / rate as f32).exp();
        for (i, s) in raw.into_iter().enumerate() {
            lp += (s - lp) * (1. - pole);
            let direct = (s + (lp - s) * distance * 0.75) / (1. + distance);
            ir[i + delay] += direct;
            ir[i + delay + reflection] += direct * distance * 0.18;
        }
        Ok(ir)
    }
}

impl Mix {
    /// Relative stereo power on a logarithmic 20 Hz to 20 kHz axis.
    pub fn response(&self, rate: u32) -> Result<Vec<f32>> {
        use rustfft::{num_complex::Complex32, FftPlanner};
        let data = self.render(rate)?;
        let n = data.len().max(16384).next_power_of_two();
        let fft = FftPlanner::new().plan_fft_forward(n);
        let mut spectrum = vec![Complex32::default(); n];
        let mut curve = vec![0f32; 321];
        for ch in 0..2 {
            spectrum.fill(Complex32::default());
            for (v, x) in spectrum.iter_mut().zip(&data) {
                v.re = x[ch];
            }
            fft.process(&mut spectrum);
            for (i, s) in curve.iter_mut().enumerate() {
                let hz = 20. * 1000f32.powf(i as f32 / 320.);
                let bin = (hz * n as f32 / rate as f32).round() as usize;
                *s += spectrum[bin.min(n / 2)].norm_sqr();
            }
        }
        let max = curve.iter().copied().fold(1e-20, f32::max);
        for v in &mut curve {
            *v = 10. * (*v / max).max(1e-10).log10();
        }
        Ok(curve)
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
            let ir = if let Some(p) = m.model {
                vec![p.impulse(rate)?]
            } else {
                cabinet::impulse(
                    m.file
                        .as_deref()
                        .ok_or("Choose an IR for each active channel")?,
                    rate,
                    0,
                    false,
                )?
            };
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
    #[test]
    fn mic_distance_moves_the_impulse_and_position_changes_its_spectrum() -> Result<()> {
        let mut mix = Mix::default();
        for m in &mut mix.mics {
            m.model = Some(Placement::default());
        }
        let center = mix.response(48000)?;
        for i in 0..3 {
            for mic in 0..4 {
                let p = Placement {
                    cabinet: i,
                    mic,
                    position: 90,
                    cm: 40,
                };
                mix.mics[0].model = Some(p);
                assert!(p.impulse(48000)?[..55].iter().all(|s| *s == 0.));
                let plot = mix.response(48000)?;
                assert!(plot.iter().all(|s| s.is_finite() && *s <= 0.));
                assert!(plot.iter().zip(&center).any(|(a, b)| (a - b).abs() > 2.));
            }
        }
        Ok(())
    }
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
