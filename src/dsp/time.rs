//! Stereo delays, modulation and room. Storage is allocated at prepare time.
//! Fractional reads interpolate adjacent frames, including across ring wrap.
use super::{Frame, Kind};
use std::f32::consts::TAU;

struct Line<const C: usize = 2> {
    data: Vec<[f32; C]>,
    cursor: usize,
    filled: usize,
}
impl<const C: usize> Line<C> {
    fn new(max: usize) -> Self {
        Self {
            data: vec![[0.; C]; max + 2],
            cursor: 0,
            filled: 0,
        }
    }
    #[inline]
    fn index(&self, age: usize) -> usize {
        if self.cursor >= age {
            self.cursor - age
        } else {
            self.cursor + self.data.len() - age
        }
    }
    fn at(&self, age: usize) -> [f32; C] {
        if age > self.filled {
            [0.; C]
        } else {
            self.data[self.index(age)]
        }
    }
    fn sample(&self, ch: usize, delay: f32) -> f32 {
        let age = delay as usize;
        if age > self.filled {
            return 0.;
        }
        let index = self.index(age);
        let a = self.data[index][ch];
        let b = if age == self.filled {
            0.
        } else if index == 0 {
            self.data[self.data.len() - 1][ch]
        } else {
            self.data[index - 1][ch]
        };
        a + (delay - age as f32) * (b - a)
    }
    fn push(&mut self, x: [f32; C]) {
        self.filled = (self.filled + 1).min(self.data.len());
        self.data[self.cursor] = x;
        self.cursor += 1;
        if self.cursor == self.data.len() {
            self.cursor = 0;
        }
    }
}

// Time changes crossfade two stationary read heads over the *whole*
// callback even when a simultaneous mix edit splits it into control steps.
#[derive(Clone, Copy)]
pub(super) struct Span {
    pub offset: usize,
    pub len: usize,
}
impl Span {
    fn fade(self, i: usize) -> f32 {
        (self.offset + i + 1) as f32 / self.len as f32
    }
    fn previous<T: Copy>(self, last: &mut Option<T>, target: T, frames: usize) -> T {
        let old = last.unwrap_or(target);
        if self.offset + frames == self.len {
            *last = Some(target);
        }
        old
    }
}

pub(super) struct Delay {
    line: Line,
    lpf: Frame,
    dark: f32,
    time: Option<f32>,
}
impl Delay {
    pub fn reset(&mut self) {
        self.line.filled = 0;
        self.lpf = [0.; 2];
        self.time = None;
    }
    pub fn new(rate: u32, kind: Kind) -> Self {
        let capacity = match kind {
            Kind::Echo => rate as usize * 6 / 10,
            Kind::Delay | Kind::Tape => rate as usize * 2,
            _ => rate as usize / 10,
        };
        Self {
            line: Line::new(capacity),
            lpf: [0.; 2],
            dark: 1. - (-TAU * 3200. / rate as f32).exp(),
            time: None,
        }
    }
    pub fn run(&mut self, kind: Kind, block: &mut [Frame], rate: f32, p: [f32; 3], span: Span) {
        if kind == Kind::Echo {
            let n = rate as usize * 3 / 10;
            let wet = p[0] * 0.01;
            for x in block {
                let a = self.line.at(n);
                let b = self.line.at(2 * n);
                self.line.push(*x);
                for ch in 0..2 {
                    x[ch] += wet * (a[ch] + b[ch] * (0.28 / 0.55));
                }
            }
            return;
        }
        let target = rate * p[0] / 1000.;
        let old = span.previous(&mut self.time, target, block.len());
        let mix = if kind == Kind::Doubler { p[1] } else { p[2] } * 0.01;
        for (i, x) in block.iter_mut().enumerate() {
            let mut next = *x;
            for ch in 0..2 {
                let mut wet = self.line.sample(ch, target);
                if old != target {
                    let previous = self.line.sample(ch, old);
                    wet = previous + (wet - previous) * span.fade(i);
                }
                if kind == Kind::Tape {
                    self.lpf[ch] += self.dark * (wet - self.lpf[ch]);
                    wet = self.lpf[ch];
                }
                if kind == Kind::Doubler {
                    if ch == 1 {
                        x[ch] += mix * (wet - x[ch]);
                    }
                } else {
                    next[ch] += wet * p[1] * 0.01;
                    x[ch] += mix * wet;
                }
            }
            self.line.push(next);
        }
    }
}

// Four staggered delay lines coupled by a normalized Hadamard matrix.
pub(super) struct Room {
    lines: [Vec<f32>; 4],
    cursor: [usize; 4],
    lp: [f32; 4],
    filled: usize,
}
impl Room {
    pub fn reset(&mut self) {
        self.filled = 0;
        self.lp = [0.; 4];
    }
    pub fn new(rate: u32) -> Self {
        Self {
            lines: [29.7, 37.1, 41.1, 43.7]
                .map(|ms| vec![0.; (rate as f32 * ms / 1000.).round() as usize]),
            cursor: [0; 4],
            lp: [0.; 4],
            filled: 0,
        }
    }
    pub fn run(&mut self, block: &mut [Frame], rate: f32, p: [f32; 3]) {
        let damp = 1. - (-TAU * (8800. - 82. * p[1]) / rate).exp();
        let feedback = (0.51 + 0.0045 * p[0]) * 0.5;
        for x in block {
            for i in 0..4 {
                if self.filled >= self.lines[i].len() {
                    self.lp[i] += damp * (self.lines[i][self.cursor[i]] - self.lp[i]);
                }
            }
            self.filled = self.filled.saturating_add(1);
            let [a, b, c, d] = self.lp;
            let sum = [a + b + c + d, a - b + c - d, a + b - c - d, a - b - c + d];
            for (i, value) in sum.into_iter().enumerate() {
                self.lines[i][self.cursor[i]] = 0.5 * x[i % 2] + feedback * value;
                self.cursor[i] += 1;
                if self.cursor[i] == self.lines[i].len() {
                    self.cursor[i] = 0;
                }
            }
            x[0] += p[2] * 0.005 * sum[1];
            x[1] += p[2] * 0.005 * sum[2];
        }
    }
}

pub(super) struct Modulator {
    line: Line,
    phase: f32,
    ap: [[f32; 4]; 2],
}
impl Modulator {
    pub fn reset(&mut self) {
        self.line.filled = 0;
        self.phase = 0.;
        self.ap = [[0.; 4]; 2];
    }
    pub fn new(rate: u32) -> Self {
        Self {
            line: Line::new(rate as usize / 16),
            phase: 0.,
            ap: [[0.; 4]; 2],
        }
    }
    pub fn run(&mut self, kind: Kind, block: &mut [Frame], rate: f32, p: [f32; 3]) {
        if kind == Kind::Pitch {
            self.pitch(block, rate, p);
            return;
        }
        let step = p[0] * 0.001 / rate;
        let depth = p[1] * 0.01;
        let mix = p[2] * 0.01;
        for x in block {
            let mut next = *x;
            for ch in 0..2 {
                let shift = if kind == Kind::Tremolo {
                    mix * 0.5
                } else {
                    0.25
                };
                let lfo = (TAU * (self.phase + shift * ch as f32)).sin();
                let wet = match kind {
                    Kind::Tremolo => {
                        x[ch] *= 1. - depth * (0.5 + 0.5 * lfo);
                        continue;
                    }
                    Kind::Phaser => {
                        let freq = 950. + depth * lfo * 870.;
                        let t = (TAU * 0.5 * freq / rate).tan();
                        let coeff = (t - 1.) / (t + 1.);
                        let mut y = x[ch];
                        for z in &mut self.ap[ch] {
                            let out = coeff * y + *z;
                            *z = y - coeff * out;
                            y = out;
                        }
                        y
                    }
                    Kind::Flanger => {
                        let v = self.line.sample(ch, rate * (0.003 + 0.0028 * lfo * depth));
                        next[ch] += 0.47 * v;
                        v
                    }
                    _ => self.line.sample(ch, rate * (0.016 + 0.005 * lfo * depth)),
                };
                x[ch] += mix * (wet - x[ch]);
            }
            self.line.push(next);
            self.phase += step;
            if self.phase >= 1. {
                self.phase -= 1.;
            }
        }
    }
    // Two moving read heads, half a grain apart, with complementary Hann fades.
    fn pitch(&mut self, block: &mut [Frame], rate: f32, p: [f32; 3]) {
        let width = rate * 0.042;
        let step = (1. - 2_f32.powf(p[0] / 12.)) / width;
        for x in block {
            let dry = *x;
            let a = self.phase;
            let b = (a + 0.5).fract();
            let fade = 0.5 - 0.5 * (TAU * a).cos();
            if step != 0. {
                for (ch, s) in x.iter_mut().enumerate() {
                    let wet = fade * self.line.sample(ch, 2. + a * width)
                        + (1. - fade) * self.line.sample(ch, 2. + b * width);
                    *s += p[1] * 0.01 * (wet - *s);
                }
            }
            self.line.push(dry);
            self.phase = (self.phase + step).rem_euclid(1.);
        }
    }
}

// Two synchronized taps: quarter left, dotted eighth right. Each tap
// feeds both inputs. Bound the matrix row sums for arbitrary knob edits.
pub(super) struct Dual {
    line: Line,
    low: Frame,
    high: Frame,
    last: Option<Frame>,
}
impl Dual {
    pub fn new(rate: u32) -> Self {
        Self {
            line: Line::new(rate as usize * 3 / 2 + 1),
            low: [0.; 2],
            high: [0.; 2],
            last: None,
        }
    }
    pub fn reset(&mut self) {
        self.line.filled = 0;
        self.low = [0.; 2];
        self.high = [0.; 2];
        self.last = None;
    }
    fn matrix(p: &[f32]) -> [Frame; 2] {
        [[p[1], p[5]], [p[4], p[3]]].map(|row| {
            let scale = 0.01_f32.min(0.9 / (row[0] + row[1]).max(1.));
            row.map(|v| v * scale)
        })
    }
    pub fn tail(rate: usize, p: &[f32]) -> usize {
        let norm = Self::matrix(p)
            .map(|[a, b]| a + b)
            .into_iter()
            .fold(0., f32::max);
        let repeats = 1. + (0.0001_f32.ln() / norm.max(0.00001).ln()).ceil();
        (rate as f32 * (60. / p[0] * repeats + 0.05)).ceil() as usize
    }
    pub fn run(&mut self, data: &mut [Frame], rate: f32, p: &[f32], span: Span) {
        let quarter = rate * 60. / p[0];
        let times = [quarter, quarter * 0.75];
        let prev = span.previous(&mut self.last, times, data.len());
        let fb = Self::matrix(p);
        let mix = p[2] * 0.01;
        let lo = 1. - (-TAU * p[6] / rate).exp();
        let hi = 1. - (-TAU * p[7] / rate).exp();
        for (i, x) in data.iter_mut().enumerate() {
            let mut tap = [0.; 2];
            for ch in 0..2 {
                let mut v = self.line.sample(ch, times[ch]);
                if times != prev {
                    let old = self.line.sample(ch, prev[ch]);
                    v = old + (v - old) * span.fade(i);
                }
                self.low[ch] += lo * (v - self.low[ch]);
                self.high[ch] += hi * ((v - self.low[ch]) - self.high[ch]);
                tap[ch] = self.high[ch];
            }
            let feedback = fb.map(|[l, r]| l * tap[0] + r * tap[1]);
            self.line.push([x[0] + feedback[0], x[1] + feedback[1]]);
            for ch in 0..2 {
                x[ch] = (x[ch] + mix * tap[ch]) * (p[8] * 0.02);
            }
        }
    }
}

// Eight modulated delays, mixed through an orthogonal feedback matrix.
// The pre-delay is separate so it does not change the reverberation time.
pub(super) struct Hall {
    pre: Line,
    lines: [Line<1>; 8],
    lengths: [f32; 8],
    low: [f32; 8],
    high: [f32; 8],
    phase: [f32; 8],
    last: Option<f32>,
}
impl Hall {
    pub fn new(rate: u32) -> Self {
        let lengths = [23.17, 27.13, 31.63, 34.19, 37.91, 41.23, 43.51, 47.71]
            .map(|ms| ms * 0.001 * rate as f32);
        Self {
            pre: Line::new(rate as usize * 3 / 10 + 1),
            lines: lengths.map(|len| Line::new((len + 0.001 * rate as f32).ceil() as usize)),
            lengths,
            low: [0.; 8],
            high: [0.; 8],
            phase: [0.; 8],
            last: None,
        }
    }
    pub fn reset(&mut self) {
        self.pre.filled = 0;
        for line in &mut self.lines {
            line.filled = 0;
        }
        self.low = [0.; 8];
        self.high = [0.; 8];
        self.phase = [0.; 8];
        self.last = None;
    }
    fn rt60(decay: f32) -> f32 {
        0.45 + decay * 0.043
    }
    pub fn tail(rate: usize, p: &[f32]) -> usize {
        ((p[0] * 0.001 + 1.5 * Self::rt60(p[1]) + 0.1) * rate as f32).ceil() as usize
    }
    pub fn run(&mut self, data: &mut [Frame], rate: f32, p: &[f32], span: Span) {
        let wait = rate * p[0] * 0.001;
        let prev = span.previous(&mut self.last, wait, data.len());
        let feedback = self
            .lengths
            .map(|len| 0.001_f32.powf(len / (rate * Self::rt60(p[1]))));
        let low = 1. - (-TAU * 270. / rate).exp();
        let high = 1. - (-TAU * 3800. / rate).exp();
        let mix = p[2] * 0.01;
        let modulation = p[5] * 0.000005 * rate;
        let increments: [f32; 8] = std::array::from_fn(|j| (0.31 + j as f32 * 0.047) / rate);
        for (i, x) in data.iter_mut().enumerate() {
            let mut early = [0.; 2];
            for ch in 0..2 {
                let read = |age: f32| {
                    if age == 0. {
                        x[ch]
                    } else {
                        self.pre.sample(ch, age)
                    }
                };
                early[ch] = read(wait);
                if wait != prev {
                    let a = read(prev);
                    early[ch] = a + (early[ch] - a) * span.fade(i);
                }
            }
            self.pre.push(*x);
            let mut taps = [0.; 8];
            for (j, v) in taps.iter_mut().enumerate() {
                self.phase[j] += increments[j];
                self.phase[j] -= self.phase[j].floor();
                let age = self.lengths[j] + modulation * (self.phase[j] * 4. - 2.).abs();
                let z = self.lines[j].sample(0, age);
                self.low[j] += low * (z - self.low[j]);
                self.high[j] += high * (z - self.high[j]);
                *v = z - p[3] * 0.007 * self.low[j] - p[4] * 0.008 * (z - self.high[j]);
            }
            let mut wet = early.map(|v| 0.24 * v);
            for (j, &v) in taps.iter().enumerate() {
                wet[j % 2] += if j & 2 == 0 { 0.36 * v } else { -0.36 * v };
            }
            // Fixed-size Hadamard stages preserve the addition order.
            fn butterfly<const N: usize>(taps: &mut [f32; 8]) {
                for group in taps.as_chunks_mut::<N>().0 {
                    let (left, right) = group.split_at_mut(N / 2);
                    for (a, b) in left.iter_mut().zip(right) {
                        (*a, *b) = (*a + *b, *a - *b);
                    }
                }
            }
            butterfly::<2>(&mut taps);
            butterfly::<4>(&mut taps);
            butterfly::<8>(&mut taps);
            for (j, line) in self.lines.iter_mut().enumerate() {
                let input = early[j % 2] * if j < 4 { 0.43 } else { -0.43 };
                line.push([input + taps[j] * feedback[j] * 0.353_553_38]);
            }
            x[0] += mix * wet[0];
            x[1] += mix * wet[1];
        }
    }
}

/// Independent taps, cross-feedback, reverse grains or a four-tap rhythm.
pub(super) struct Stereo {
    line: Line,
    tone: Frame,
    phase: f32,
    reverse: Frame,
    last: Option<Frame>,
}
impl Stereo {
    pub fn new(rate: u32) -> Self {
        Self {
            line: Line::new(4 * rate as usize + 4),
            tone: [0.; 2],
            phase: 0.,
            reverse: [0.; 2],
            last: None,
        }
    }
    pub fn reset(&mut self) {
        self.line.filled = 0;
        self.tone = [0.; 2];
        self.reverse = [0.; 2];
        self.phase = 0.;
        self.last = None;
    }
    pub fn tail(rate: usize, p: &[f32]) -> usize {
        let repeats = 1. + (0.0001_f32.ln() / (p[1] * 0.01).max(0.00001).ln()).ceil();
        let factor = match p[6] as usize {
            2 => 2.,
            3 => 1.5,
            _ => 1.,
        };
        (rate as f32 * (p[0].max(p[3]) * 0.001 * factor + 0.005) * repeats).ceil() as usize
    }
    pub fn run(&mut self, data: &mut [Frame], rate: f32, p: &[f32], span: Span) {
        let times = [p[0], p[3]].map(|t| t * rate * 0.001);
        let prev = span.previous(&mut self.last, times, data.len());
        let mode = p[6] as usize;
        let tone = 1. - (-TAU * (1150. + p[4] * 136.) / rate).exp();
        for (i, x) in data.iter_mut().enumerate() {
            let mut next = *x;
            if mode == 1 {
                next = [(x[0] + x[1]) * 0.5, 0.];
            }
            let wobble = if p[5] > 0. {
                (TAU * self.phase).sin() * rate * 0.000018 * p[5]
            } else {
                0.
            };
            self.phase = (self.phase + 0.73 / rate).fract();
            for ch in 0..2 {
                let t = times[ch];
                let mut wet = if mode == 2 {
                    let a = self.reverse[ch];
                    let b = (a + 0.5).fract();
                    let w = 0.5 - 0.5 * (TAU * a).cos();
                    self.reverse[ch] = (a + 1. / t).fract();
                    w * self.line.sample(ch, 2. + 2. * a * t)
                        + (1. - w) * self.line.sample(ch, 2. + 2. * b * t)
                } else {
                    let mut tap = self.line.sample(ch, t + wobble);
                    if prev != times {
                        let old = self.line.sample(ch, prev[ch] + wobble);
                        tap = old + (tap - old) * span.fade(i);
                    }
                    if mode == 3 {
                        let ratio = if ch == 0 { 0.75 } else { 1.5 };
                        tap = 0.6 * tap + 0.4 * self.line.sample(ch, times[0] * ratio);
                    }
                    tap
                };
                self.tone[ch] += tone * (wet - self.tone[ch]);
                wet = self.tone[ch];
                next[if mode == 1 { 1 - ch } else { ch }] += wet * p[1] * 0.01;
                x[ch] = (x[ch] + p[2] * 0.01 * wet) * p[7] * 0.02;
            }
            self.line.push(next);
        }
    }
}

// Three parallel moving-head shifters read a common dry delay line.
pub(super) struct Voices {
    line: Line,
    phase: [f32; 3],
}
impl Voices {
    pub fn new(rate: u32) -> Self {
        Self {
            line: Line::new(rate as usize / 16),
            phase: [0.; 3],
        }
    }
    pub fn reset(&mut self) {
        self.line.filled = 0;
        self.phase = [0.; 3];
    }
    pub fn run(&mut self, data: &mut [Frame], rate: f32, p: &[f32]) {
        let width = rate * 0.042;
        let steps = [0, 2, 4].map(|i| (1. - 2_f32.powf(p[i] / 12.)) / width);
        let scale = 1. / (p[1] + p[3] + p[5]).max(1.);
        for x in data {
            let mut wet = [0.; 2];
            for (i, phase) in self.phase.iter_mut().enumerate() {
                let volume = p[i * 2 + 1] * scale;
                if volume == 0. {
                    continue;
                }
                let a = *phase;
                let b = (a + 0.5).fract();
                let fade = 0.5 - 0.5 * (TAU * a).cos();
                for ch in 0..2 {
                    wet[ch] += volume
                        * if steps[i] == 0. {
                            x[ch]
                        } else {
                            fade * self.line.sample(ch, 2. + a * width)
                                + (1. - fade) * self.line.sample(ch, 2. + b * width)
                        };
                }
                *phase = (*phase + steps[i]).rem_euclid(1.);
            }
            self.line.push(*x);
            for ch in 0..2 {
                x[ch] += p[6] * 0.01 * (wet[ch] - x[ch]);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Line;

    #[test]
    fn fractional_delay_matches_adjacent_reads_across_wrap_and_reset() {
        let mut line = Line::<2>::new(7);
        for _ in 0..2 {
            for i in 0..23 {
                for age in 1..=7 {
                    for ch in 0..2 {
                        let a = line.at(age)[ch];
                        let b = line.at(age + 1)[ch];
                        let actual = line.sample(ch, age as f32 + 0.25);
                        assert_eq!(actual, a + 0.25 * (b - a));
                    }
                }
                line.push([0.1 * i as f32, -0.17 * i as f32]);
            }
            line.filled = 0;
        }
    }
}
