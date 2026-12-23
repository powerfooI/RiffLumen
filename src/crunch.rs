//! Small self-contained guitar drive with a band-limited output.
//! No model files, look-ahead or allocations on the audio thread.
use std::f32::consts::TAU;

#[derive(Clone)]
pub(crate) struct Crunch {
    previous: f32,
    bass: f32,
    bass_coeff: f32,
    low_mid: f32,
    mid_coeff: f32,
    speaker: Biquad,
    rolloff: Biquad,
}

impl Crunch {
    const OS: usize = 4;

    pub fn new(rate: u32) -> Self {
        let fs = rate as f32;
        let high_rate = fs * Self::OS as f32;
        Self {
            previous: 0.,
            bass: 0.,
            bass_coeff: 1. - (-TAU * 74. / fs).exp(),
            low_mid: 0.,
            mid_coeff: 1. - (-TAU * 640. / fs).exp(),
            speaker: Biquad::lowpass(high_rate, 3200., 0.94),
            rolloff: Biquad::lowpass(high_rate, 5400., 0.69),
        }
    }

    pub fn process(&mut self, block: &mut [f32]) {
        for x in block {
            // Trim sub-bass and tighten low mids before saturation.
            self.bass += self.bass_coeff * (*x - self.bass);
            let high = *x - self.bass;
            self.low_mid += self.mid_coeff * (high - self.low_mid);
            let drive = 62. * (high - 0.54 * self.low_mid);
            // Interpolate into the nonlinearity, then filter before decimation.
            let step = (drive - self.previous) / Self::OS as f32;
            // Group the independent saturation calls before the two feedback filters.
            let clipped: [f32; Self::OS] =
                std::array::from_fn(|i| (self.previous + step * (i + 1) as f32).tanh());
            let mut y = 0.;
            for sample in clipped {
                y = self.rolloff.tick(self.speaker.tick(sample));
            }
            self.previous = drive;
            *x = y * 0.18;
        }
    }
}

// Transposed direct form II, symmetric low-pass numerator (b, 2b, b).
#[derive(Clone)]
pub(crate) struct Biquad {
    b: f32,
    a1: f32,
    a2: f32,
    z1: f32,
    z2: f32,
}

impl Biquad {
    pub(crate) fn lowpass(rate: f32, cutoff: f32, q: f32) -> Self {
        let (sin, cos) = (TAU * cutoff / rate).sin_cos();
        let alpha = sin / (2. * q);
        let a0 = 1. + alpha;
        Self {
            b: (1. - cos) / (2. * a0),
            a1: -2. * cos / a0,
            a2: (1. - alpha) / a0,
            z1: 0.,
            z2: 0.,
        }
    }

    pub(crate) fn tick(&mut self, x: f32) -> f32 {
        let b = x * self.b;
        let y = b + self.z1;
        self.z1 = 2. * b - self.a1 * y + self.z2;
        self.z2 = b - self.a2 * y;
        y
    }
}
