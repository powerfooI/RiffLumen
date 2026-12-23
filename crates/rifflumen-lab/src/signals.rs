//! Versioned, synthetic inputs. No recordings, random state or external assets.
use rifflumen::{practice::loudness, Format, Frame};
use serde::{Deserialize, Serialize};
use std::f64::consts::TAU;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub(super) enum Probe {
    Plucks,
    PalmMute,
    Strum,
    Bend,
    Harmonics,
    Bass,
    Sine,
}

pub(super) const ALL: [Probe; 7] = [
    Probe::Plucks,
    Probe::PalmMute,
    Probe::Strum,
    Probe::Bend,
    Probe::Harmonics,
    Probe::Bass,
    Probe::Sine,
];

impl Probe {
    pub(super) fn name(self) -> &'static str {
        match self {
            Self::Plucks => "plucks",
            Self::PalmMute => "palm-mute",
            Self::Strum => "strum",
            Self::Bend => "bend",
            Self::Harmonics => "harmonics",
            Self::Bass => "bass",
            Self::Sine => "sine",
        }
    }

    pub(super) fn signal(self, format: Format) -> Vec<Frame> {
        let rate = format.rate as usize;
        let mut data = vec![[0.; 2]; (4 * rate).div_ceil(format.size) * format.size];
        // All takes end with two seconds of silence for tails. A final partial
        // block is zero padded, including at rates such as 44.1 kHz.
        let active = &mut data[..2 * rate];
        let mut note = |start_ms: usize, hz: f64, level: f64, decay: f64| {
            for (i, x) in active[start_ms * rate / 1000..].iter_mut().enumerate() {
                let t = i as f64 / rate as f64;
                let phase = TAU * hz * t;
                let env = (t * 1000.).min(1.) * (-decay * t).exp();
                let sample = phase.sin() + 0.35 * (phase * 2.).sin() + 0.18 * (phase * 5.).sin();
                *x = [x[0] + (level * env * sample) as f32; 2];
            }
        };
        match self {
            Self::Plucks => {
                for (x, v) in active.iter_mut().zip(loudness::reference(format.rate)) {
                    *x = [v; 2];
                }
            }
            Self::PalmMute => {
                // Repeat the same note at four picking strengths to exercise gates and drive.
                for (i, level) in [0.012, 0.045, 0.14, 0.34]
                    .into_iter()
                    .cycle()
                    .take(16)
                    .enumerate()
                {
                    note(i * 125, 82.41, level, 43.);
                }
            }
            Self::Strum => {
                for (i, hz) in [82.41, 123.47, 164.81, 207.65, 246.94, 329.63]
                    .into_iter()
                    .enumerate()
                {
                    note(i * 13, hz, 0.038, 3.);
                    note(1000 + (5 - i) * 13, hz, 0.092, 4.);
                }
            }
            Self::Bend => {
                // Integrate instantaneous frequency so the whole-step bend is phase continuous.
                let mut phase: f64 = 0.;
                for (i, x) in active.iter_mut().enumerate() {
                    let t = i as f64 / rate as f64;
                    let bend = ((t - 0.25) / 0.5).clamp(0., 1.);
                    let hz = 329.63 * 2_f64.powf(bend / 6.);
                    *x = [(0.21 * (t * 500.).min(1.) * (-1.8 * t).exp() * phase.sin()) as f32; 2];
                    phase += TAU * hz / rate as f64;
                }
            }
            Self::Harmonics => {
                for (i, multiple) in [2., 3., 4., 5.].into_iter().enumerate() {
                    note(i * 500, 329.63 * multiple, 0.095, 6.);
                }
            }
            Self::Bass => {
                for (i, hz) in [41.20, 55., 73.42, 98.].into_iter().enumerate() {
                    note(i * 500, hz, 0.22, 5.);
                }
            }
            Self::Sine => {
                for (i, x) in active.iter_mut().enumerate() {
                    *x = [(0.1 * (TAU * 1000. * i as f64 / rate as f64).sin()) as f32; 2];
                }
            }
        }
        data
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn probes_are_deterministic_bounded_and_include_a_silent_tail() {
        let format = Format {
            rate: 44100,
            size: 512,
        };
        for probe in ALL {
            let data = probe.signal(format);
            assert_eq!(data, probe.signal(format));
            assert!(data.len().is_multiple_of(format.size));
            assert!(data.len() >= 4 * 44100);
            assert!(data[88200..].iter().all(|&v| v == [0.; 2]));
            assert!(data.iter().all(|[l, r]| l == r && l.abs() < 1.));
            assert!(data.iter().any(|x| x[0].abs() > 0.05));
        }
    }
}
