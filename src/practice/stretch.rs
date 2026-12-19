//! Waveform-similarity overlap-add. The transport advances in source time
//! while two short grains play at the pitch ratio. Search cost is bounded
//! independently of the file size, and stereo channels share one alignment.
use super::stream::Window;
use crate::Frame;

pub(super) struct Stretch {
    head: f64,
    previous: f64,
    age: usize,
    hop: usize,
    overlap: usize,
    ready: bool,
}

fn sample(data: &Window<'_>, pos: f64) -> Frame {
    let i = pos as usize;
    if i >= data.len {
        return [0.; 2];
    }
    let a = data[i];
    let b = data[(i + 1).min(data.len - 1)];
    let f = pos.fract() as f32;
    [a[0] + f * (b[0] - a[0]), a[1] + f * (b[1] - a[1])]
}

impl Stretch {
    pub fn new(rate: u32) -> Self {
        Self {
            head: 0.,
            previous: 0.,
            age: 0,
            hop: rate as usize * 28 / 1000,
            overlap: rate as usize * 12 / 1000,
            ready: false,
        }
    }
    pub fn reset(&mut self) {
        self.ready = false;
    }

    fn align(&self, data: &Window<'_>, target: f64, step: f64) -> f64 {
        let span = (step * self.overlap as f64) as usize;
        let stride = (span / 64).max(1);
        let old = self.head as usize;
        if old + span >= data.len || span == 0 {
            return target;
        }
        let search = span * 2 / 3;
        let lo = (target as usize).saturating_sub(search);
        let hi = (target as usize + search).min(data.len.saturating_sub(span + 1));
        if hi <= lo {
            return target;
        }
        let mut best = target;
        let mut score = f32::INFINITY;
        let coarse = (search / 72).max(1);
        let loss = |i: usize| {
            let mut error = 0.;
            for j in (0..span).step_by(stride) {
                let a = data[old + j];
                let b = data[i + j];
                let dl = a[0] - b[0];
                let dr = a[1] - b[1];
                error += dl * dl + dr * dr;
            }
            error
        };
        for i in (lo..=hi).step_by(coarse) {
            let err = loss(i);
            if err < score {
                best = i as f64;
                score = err;
            }
        }
        let center = best as usize;
        for i in center.saturating_sub(coarse).max(lo)..=(center + coarse).min(hi) {
            let err = loss(i);
            if err < score {
                best = i as f64;
                score = err;
            }
        }
        best + self.head.fract()
    }
    pub fn next(&mut self, data: &Window<'_>, pos: f64, step: f64, direct: bool) -> Frame {
        if direct {
            self.ready = false;
            return sample(data, pos);
        }
        if !self.ready {
            self.head = pos;
            self.age = self.overlap;
            self.ready = true;
        }
        if self.age >= self.hop {
            self.previous = self.head;
            self.head = self.align(data, pos, step);
            self.age = 0;
        }
        let mut out = sample(data, self.head);
        if self.age < self.overlap {
            let last = sample(data, self.previous);
            let t = self.age as f32 / self.overlap as f32;
            let mix = t * t * (3. - 2. * t);
            for ch in 0..2 {
                out[ch] = last[ch] + mix * (out[ch] - last[ch]);
            }
            self.previous += step;
        }
        self.age += 1;
        self.head += step;
        out
    }
}
