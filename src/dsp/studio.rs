//! Optional British head and closed-back cabinet. All filter histories are
//! local to the voice. Cabinet synthesis happens during rack preparation.
use super::{
    db,
    oversampling::{self, FACTOR as OS},
    rig::{pole, Low, Pick},
    Frame,
};
use crate::{cabinet, crunch::Biquad, strike::Peak};

// Sixth-order Butterworth sections. Filter the interpolated input *before*
// clipping as well as the harmonics before decimation. An image mixed back
// into the passband by a valve cannot be removed by the output filter.
fn filter(fs: f32, hz: f32) -> [Biquad; 3] {
    [0.517638, std::f32::consts::FRAC_1_SQRT_2, 1.931852].map(|q| Biquad::lowpass(fs, hz, q))
}

fn cascade<const N: usize>(sections: &mut [Biquad; N], x: f32) -> f32 {
    sections.iter_mut().fold(x, |x, stage| stage.tick(x))
}

fn valve(x: f32) -> f32 {
    x / (1. + x * x).sqrt()
}

// The antiderivative of valve(x) is sqrt(1 + x*x). Rationalize its
// divided difference to integrate across each input step without a
// near-zero denominator or a discontinuous small-step fallback.
struct Stage {
    bias: f32,
    idle: f32,
    prev: f32,
    integral: f32,
}
impl Stage {
    fn new(bias: f32) -> Self {
        Self {
            bias,
            idle: valve(bias),
            prev: bias,
            integral: (1. + bias * bias).sqrt(),
        }
    }
    fn tick(&mut self, x: f32) -> f32 {
        let x = x + self.bias;
        let integral = (1. + x * x).sqrt();
        let y = (x + self.prev) / (integral + self.integral);
        self.prev = x;
        self.integral = integral;
        y - self.idle
    }
}

pub(super) struct Head {
    pick: Option<Pick>,
    prev: f32,
    input_stage: Stage,
    cold_stage: Stage,
    driver: Stage,
    power: Stage,
    fs: f32,
    up: [Biquad; 3],
    down: [Biquad; 5],
    bright: Low,
    coupling: Low,
    plate: [Low; 3],
    dc: Low,
    bass: Low,
    treble: Low,
    feedback: Low,
    supply: f32,
    output: Low,
}

impl Head {
    pub(super) fn new(rate: u32, dynamic: bool) -> Self {
        let pick = dynamic.then(|| Pick::new(rate));
        let rate = rate as f32;
        let fs = rate * OS as f32;
        Self {
            fs,
            pick,
            prev: 0.,
            input_stage: Stage::new(0.),
            cold_stage: Stage::new(0.45),
            driver: Stage::new(-0.12),
            power: Stage::new(0.),
            up: filter(fs, (rate * 0.31).min(20000.)),
            // Steeper decimation skirt preserves the upper mids while rejecting foldback.
            down: [
                0.506233,
                0.561163,
                std::f32::consts::FRAC_1_SQRT_2,
                1.101345,
                3.196227,
            ]
            .map(|q| Biquad::lowpass(fs, (rate * 0.257).min(11500.), q)),
            bright: Low::default(),
            coupling: Low::default(),
            plate: [Low::default(); 3],
            dc: Low::default(),
            bass: Low::default(),
            treble: Low::default(),
            feedback: Low::default(),
            supply: 0.,
            output: Low::default(),
        }
    }

    pub(super) fn run(&mut self, block: &mut [Frame], p: &[f32]) {
        let fs = self.fs;
        let drive = 8. * db((p[0] - 50.) * 0.36) * (p[0] / 5.).min(1.);
        let boost = 1.1 - 0.009 * p[0];
        let bright = pole(fs, 1250.);
        let coupling = pole(fs, 115.);
        let limit = pole(fs, 22000.);
        let plate = pole(fs, 10600.);
        let dc = pole(fs, 38.);
        let output = pole(fs, 24.);
        let presence = pole(fs, 3100.);
        let attack = 1. - (-1. / (0.012 * fs)).exp();
        let release = 1. - (-1. / (0.105 * fs)).exp();

        // Split before the power stage. The mid control loads both branches,
        // so changing it also moves the two turnover frequencies.
        let mid = p[4] * 0.01;
        let bass = pole(fs, 230. - 100. * mid);
        let treble = pole(fs, 1250. + 850. * mid);
        let low_gain = db((p[3] - 50.) * 0.16);
        let mid_gain = db((p[4] - 50.) * 0.17 - 1.5);
        let high_gain = db((p[5] - 50.) * 0.15);
        let master = p[2] * 0.028;
        let bite = (p[1] - 35.) * 0.011;

        oversampling::batches(block, |frames, phases| {
            for (out, frame) in phases.iter_mut().zip(frames.iter()) {
                let x = (frame[0] + frame[1]) * 0.5;
                let drive = drive * self.pick.as_mut().map_or(1., |pick| pick.drive(x));
                let step = (x - self.prev) / OS as f32;
                for (i, v) in out.iter_mut().enumerate() {
                    let input = cascade(&mut self.up, self.prev + step * (i + 1) as f32);
                    *v = drive * (input + boost * self.bright.high(input, bright));
                }
                self.prev = x;
            }
            let buf = phases.as_flattened_mut();
            for v in buf.iter_mut() {
                *v = self.input_stage.tick(*v);
            }
            for v in buf.iter_mut() {
                *v = 3.5 * self.coupling.high(self.plate[0].tick(*v, limit), coupling);
            }
            for v in buf.iter_mut() {
                *v = self.cold_stage.tick(*v);
            }
            for v in buf.iter_mut() {
                *v = 1.95 * self.plate[1].tick(*v, plate);
            }
            for v in buf.iter_mut() {
                *v = self.driver.tick(*v);
            }
            for v in buf.iter_mut() {
                let ac = self.dc.high(self.plate[2].tick(*v, limit), dc);
                let low = self.bass.tick(ac, bass);
                let high = self.treble.high(ac, treble);
                let tone = low * low_gain + (ac - low - high) * mid_gain + high * high_gain;
                *v = master * (tone + bite * self.feedback.high(tone, presence));
            }
            // Rectified demand pulls the supply down on a sustained note.
            // The slower recharge keeps the very first attack distinct.
            for v in buf.iter_mut() {
                let demand = v.abs().min(1.);
                let speed = if demand > self.supply {
                    attack
                } else {
                    release
                };
                self.supply += speed * (demand - self.supply);
                *v /= 1. + 0.36 * self.supply;
            }
            for v in buf.iter_mut() {
                *v = self.power.tick(*v);
            }
            for (samples, frame) in phases.iter().zip(frames.iter_mut()) {
                let mut y = 0.;
                for &v in samples {
                    y = cascade(&mut self.down, self.output.high(v, output));
                }
                *frame = [y * 0.274; 2];
            }
        });
    }
}

// Positions run from the dust cap to the rim, then angled and distant.
// Distances in metres relative to one driver of a 2 by 2 baffle.
pub(super) fn cabinet(rate: u32, mic: usize, position: usize) -> Vec<f32> {
    let fs = cabinet::MODEL_RATE as f32;
    let (offset, depth, axis): (f32, f32, f32) = [
        (0., 0.055, 1.),
        (0.038, 0.055, 0.95),
        (0.084, 0.055, 0.87),
        (0.126, 0.055, 0.74),
        (0.068, 0.085, 0.67),
        (0.06, 0.34, 0.83),
    ][position];
    let (bandwidth, proximity, presence) = [
        (1., 1.5, 3.),
        (0.81, 3., -1.),
        (1.13, 0.5, 1.5),
        (0.94, -1., 0.),
    ][mic];
    let depth = if mic == 3 { depth + 0.45 } else { depth };
    let direct = depth.hypot(offset);
    let mut ir = vec![0.; (fs * 0.048) as usize];
    // Keep the nearest path at time zero. Split fractional arrivals
    // between adjacent taps before converting the completed impulse.
    let mut tap = |metres: f32, gain: f32| {
        let at = metres * fs / 343.;
        let i = at as usize;
        ir[i] += gain * (1. - at.fract());
        ir[i + 1] += gain * at.fract();
    };
    tap(0., 0.9);
    for (x, y) in [(0.33, 0.), (0., 0.33), (0.33, 0.33)] {
        let path = depth.hypot((x - offset).hypot(y));
        tap(path - direct, 0.32 * direct / path);
    }
    tap(0.096 + offset * 0.4, -0.14);
    tap(0.56 + depth, -0.09);
    let mut bass = [Low::default(); 2];
    let cut = pole(fs, 77.);
    let mut eq = [
        (112., 1.4, 6.7 + proximity * 0.055 / depth),
        (205., 1.3, 1.5),
        (370., 1.8, -3.3),
        (770., 1.1, -2.7),
        (1580., 2.4, -2.),
        (2430., 2., 2.2),
        (2970., 4.8, -3.4),
        (3570., 2.5, 3.8 * axis + presence),
        (4160., 5., -3.5),
        (4640., 3., 3. * axis),
    ]
    .map(|(f, q, g)| Peak::new(fs, f, q, g));
    let mut lp = filter(fs, 5740. * bandwidth * axis);
    for sample in &mut ir {
        for section in &mut bass {
            *sample = section.high(*sample, cut);
        }
        for section in &mut eq {
            *sample = section.tick(*sample);
        }
        *sample = cascade(&mut lp, *sample);
    }
    cabinet::model_impulse(ir, rate)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cabinet_placement_is_rate_stable_and_rolls_off_toward_the_rim() {
        for rate in [32000, 44100, 48000, 96000, 192000] {
            let response = |ir: &[f32], hz: f64| {
                let mut re = 0.;
                let mut im = 0.;
                for (i, &x) in ir.iter().enumerate() {
                    let (s, c) =
                        (std::f64::consts::TAU * hz * i as f64 / f64::from(rate)).sin_cos();
                    re += f64::from(x) * c;
                    im += f64::from(x) * s;
                }
                re.hypot(im)
            };
            for mic in 0..4 {
                let center = cabinet(rate, mic, 0);
                for pos in 0..6 {
                    let ir = cabinet(rate, mic, pos);
                    assert!(ir.iter().all(|x| x.is_finite()));
                    let bass = response(&ir, 112.);
                    assert!((0.5..4.).contains(&bass));
                    assert!(response(&ir, 11000.) < bass * 0.09);
                    if pos == 3 {
                        assert!(response(&ir, 5300.) < response(&center, 5300.) * 0.8);
                    }
                }
            }
        }
    }
}
