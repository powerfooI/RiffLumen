//! One shared prefix, two complementary branches and the existing POST bus.
use super::{db, Frame};
use crate::preset::{Branch, Routing};

struct Return {
    gain: Frame,
    delay: Vec<Frame>,
    cursor: usize,
}
impl Return {
    fn new(branch: Branch, scale: f32) -> Self {
        let gain = scale * db(branch.db as f32) * if branch.invert { -1. } else { 1. };
        let pan = branch.pan as f32 * 0.01;
        Self {
            gain: [gain * (1. - pan.max(0.)), gain * (1. + pan.min(0.))],
            delay: vec![[0.; 2]; branch.delay as usize],
            cursor: 0,
        }
    }
    fn apply(&mut self, data: &mut [Frame]) {
        for x in data {
            if !self.delay.is_empty() {
                std::mem::swap(x, &mut self.delay[self.cursor]);
                self.cursor = (self.cursor + 1) % self.delay.len();
            }
            x[0] *= self.gain[0];
            x[1] *= self.gain[1];
        }
    }
}

pub(super) struct Router {
    pub prefix: usize,
    coeff: f32,
    low: Frame,
    returns: [Return; 2],
}

impl Router {
    pub fn new(r: Routing, rate: u32) -> Self {
        let hz = (r.hz as f32).min(rate as f32 * 0.49);
        let g = (std::f32::consts::PI * hz / rate as f32).tan();
        let scale = if r.hz == 0 { 1. } else { 2. };
        Self {
            prefix: r.prefix as usize,
            coeff: g / (1. + g),
            low: [0.; 2],
            returns: r.branches.map(|b| Return::new(b, scale)),
        }
    }
    pub fn reset(&mut self) {
        self.low = [0.; 2];
        for r in &mut self.returns {
            r.cursor = 0;
            r.delay.fill([0.; 2]);
        }
    }
    pub fn split(&mut self, a: &mut [Frame], b: &mut [Frame]) {
        if self.coeff == 0. {
            b.copy_from_slice(a);
            return;
        }
        // Complementary first-order bands. Compensate for the linear
        // blend so a centered pair of unity paths reconstructs the input.
        for (x, y) in a.iter_mut().zip(b) {
            for ch in 0..2 {
                let v = self.coeff * (x[ch] - self.low[ch]);
                let low = self.low[ch] + v;
                self.low[ch] = low + v;
                y[ch] = x[ch] - low;
                x[ch] = low;
            }
        }
    }
    pub fn mix(&mut self, a: &mut [Frame], b: &mut [Frame]) {
        self.returns[0].apply(a);
        self.returns[1].apply(b);
    }
    pub fn tail(&self, rate: usize) -> usize {
        self.returns
            .iter()
            .map(|r| r.delay.len())
            .max()
            .unwrap_or_default()
            + if self.coeff == 0. { 0 } else { rate / 10 }
    }
}
