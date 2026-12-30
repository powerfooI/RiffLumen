//! Offline loudness estimates for comparing rigs on a common input.
//! Never called by the live processor. No gain is written to the preset.
use super::Track;
use crate::{preset::Preset, Format, Frame, Rack, Result};
use std::f64::consts::PI;

/// The same two seconds of plucked notes used by the factory importer.
pub fn reference(rate: u32) -> Vec<f32> {
    use std::f32::consts::TAU;
    let mut signal = Vec::with_capacity(rate as usize * 2);
    for hz in [82.41, 110., 146.83, 196., 246.94, 329.63, 55., 164.81] {
        for i in 0..rate / 4 {
            let t = i as f32 / rate as f32;
            let phase = TAU * t * hz;
            let pick = (t * 1800.).min(1.) * (-12. * t).exp();
            let tone = phase.sin()
                + 0.5 * (2. * phase).sin()
                + 0.28 * (3. * phase).sin()
                + 0.16 * (7. * phase).sin();
            signal.push(0.175 * tone * pick);
        }
    }
    signal
}

// K weighting. Design the two sections at the session rate so the same dry
// passage can be used for 44.1, 48 and 96 kHz boards, including NAM.
#[derive(Clone, Copy)]
struct Section {
    b: [f64; 3],
    a: [f64; 2],
    z: [f64; 2],
}
impl Section {
    fn new(rate: u32, hz: f64, q: f64, shelf: bool) -> Self {
        let k = (PI * hz / f64::from(rate)).tan();
        let d = 1. + k / q + k * k;
        let b = if shelf {
            let h = 10_f64.powf(3.999843853973347 / 20.);
            let m = h.powf(0.4996667741545416) * k / q;
            [h + m + k * k, 2. * (k * k - h), h - m + k * k].map(|v| v / d)
        } else {
            [1., -2., 1.]
        };
        Self {
            b,
            a: [2. * (k * k - 1.) / d, (1. - k / q + k * k) / d],
            z: [0.; 2],
        }
    }
    fn tick(&mut self, x: f64) -> f64 {
        let y = self.b[0] * x + self.z[0];
        self.z = [
            self.b[1] * x - self.a[0] * y + self.z[1],
            self.b[2] * x - self.a[1] * y,
        ];
        y
    }
}

// Stereo integrated loudness over overlapping 400 ms windows, with an
// absolute gate and a relative gate 10 LU below the first pass.
/// Integrated stereo LUFS for a rendered passage. Silence and passages
/// shorter than a gate window have no measured loudness.
pub fn integrated(samples: &[Frame], rate: u32) -> Option<f32> {
    if !(32000..=192000).contains(&rate) {
        return None;
    }
    let mut shelf = [Section::new(rate, 1681.974450955533, 0.7071752369554196, true); 2];
    let mut low = [Section::new(rate, 38.13547087602444, 0.5003270373238773, false); 2];
    let hop = rate as usize / 10;
    let energy: Vec<f64> = samples
        .chunks_exact(hop)
        .map(|slice| {
            let mut power = 0.;
            for pair in slice {
                for i in 0..2 {
                    let x = low[i].tick(shelf[i].tick(pair[i].into()));
                    power += x * x;
                }
            }
            power / hop as f64
        })
        .collect();
    let floor = 10_f64.powf((-70. + 0.691) / 10.);
    let average = |threshold| {
        let mut n = 0;
        let mut sum = 0.;
        for window in energy.windows(4) {
            let mean = window.iter().sum::<f64>() / 4.;
            if mean > threshold {
                sum += mean;
                n += 1;
            }
        }
        (n != 0).then(|| sum / n as f64)
    };
    let power = average(floor.max(average(floor)? / 10.))?;
    let value = (10. * power.log10() - 0.691) as f32;
    value.is_finite().then_some(value)
}

/// Measure up to six seconds of the unshifted dry take, or use the shared
/// reference when playing live. A silent take never suggests a boost.
pub fn measure(board: &Preset, format: Format, take: Option<&Track>) -> Result<Option<f32>> {
    measure_with_locks(board, format, take, Default::default())
}

pub fn measure_with_locks(
    board: &Preset,
    format: Format,
    take: Option<&Track>,
    locks: crate::dsp::locks::Locks,
) -> Result<Option<f32>> {
    let mut audio = dry_input(format, take)?;
    render(board, format, locks, &mut audio)?;
    Ok(integrated(&audio, format.rate))
}

pub(crate) fn dry_input(format: Format, take: Option<&Track>) -> Result<Vec<Frame>> {
    format.validate()?;
    let rate = format.rate as usize;
    Ok(if let Some(t) = take.filter(|t| t.reamp) {
        let ratio = t.rate as f64 / rate as f64;
        let n = ((t.len as f64 / ratio) as usize).min(6 * rate);
        let mut input = vec![[0.; 2]; t.len.min(6 * t.rate as usize + 1)];
        t.samples.read(0, &mut input)?;
        (0..n)
            .map(|i| {
                let pos = i as f64 * ratio;
                let a = input[pos as usize];
                let b = input[(pos as usize + 1).min(t.len - 1)];
                std::array::from_fn(|c| a[c] + (b[c] - a[c]) * pos.fract() as f32)
            })
            .collect()
    } else {
        reference(format.rate).into_iter().map(|v| [v; 2]).collect()
    })
}

pub(crate) fn render(
    board: &Preset,
    format: Format,
    locks: crate::dsp::locks::Locks,
    audio: &mut Vec<Frame>,
) -> Result<()> {
    let mut rack = Rack::prepare(board, format)?;
    rack.initialize_locks(&locks.parameters(board));
    let mut globals = crate::dsp::locks::GlobalFx::new(format, locks)?;
    let len = audio.len();
    audio.resize(len.div_ceil(format.size) * format.size, [0.; 2]);
    for block in audio.chunks_exact_mut(format.size) {
        globals.before(&mut rack, block);
        rack.process(block);
        globals.after(&mut rack, block);
    }
    audio.truncate(len);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn preview_uses_the_same_resampled_di_and_only_matches_playback_levels() -> Result<()> {
        use crate::tone_match::ListeningSet;
        let format = Format {
            rate: 48000,
            size: 128,
        };
        let a = Preset::empty("Original");
        let mut b = a.clone();
        b.level_db = -9;
        let take = Track::from_samples(
            reference(44100).into_iter().map(|v| [v; 2]).collect(),
            44100,
            true,
        );
        let before = b.clone();
        let audio = ListeningSet::presets(&a, &b, format, Default::default(), Some(&take))?;
        assert_eq!(b, before);
        assert_eq!(audio.frames(), 120000);
        assert_eq!(audio.count(), 2);
        for i in 0..audio.frames() {
            assert!((audio.sample(0, i)[0] - audio.sample(1, i)[0]).abs() < 0.00001);
        }
        assert!(audio.lufs() <= -21.);
        for side in 0..2 {
            let clip: Vec<_> = (0..audio.frames()).map(|i| audio.sample(side, i)).collect();
            assert!((integrated(&clip, format.rate).unwrap() - audio.lufs()).abs() < 0.1);
            assert!(clip.as_flattened().iter().all(|x| x.abs() <= 0.709));
        }
        let silent = Track::from_samples(vec![[0.; 2]; 44100], 44100, true);
        assert!(ListeningSet::presets(&a, &b, format, Default::default(), Some(&silent)).is_err());
        Ok(())
    }

    #[test]
    fn gated_stereo_measurement_tracks_gain_and_ignores_silence() {
        for rate in [44100, 48000, 96000] {
            let format = Format { rate, size: 128 };
            let mut board = Preset::empty("dry");
            let mut samples = vec![[0.; 2]; rate as usize];
            let silent = Track::from_samples(samples.clone(), rate, true);
            assert_eq!(measure(&board, format, Some(&silent)).unwrap(), None);
            for (i, x) in samples.iter_mut().enumerate() {
                *x = [(2. * PI * 1000. * i as f64 / rate as f64).sin() as f32 * 0.1; 2];
            }
            let take = Track::from_samples(samples, rate, true);
            let a = measure(&board, format, Some(&take)).unwrap().unwrap();
            assert!((a + 20.).abs() < 0.1, "{rate} Hz, {a} LUFS");
            board.level_db = -9;
            let b = measure(&board, format, Some(&take)).unwrap().unwrap();
            assert!((a - b - 9.).abs() < 0.01);
        }
    }
}
