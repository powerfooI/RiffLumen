//! Live control smoothing. Keep target values separate from the last values
//! actually heard, so a new controller event can interrupt a ramp.
use super::{db, Frame, Kind, MAX_PARAMS};

pub(super) type Values = [f32; MAX_PARAMS];

pub(super) struct Motion {
    pub current: Values,
    pub left: usize,
}

impl Motion {
    pub fn new(current: Values) -> Self {
        Self { current, left: 0 }
    }

    pub fn start(&mut self, kind: Kind, to: &Values, rate: u32) {
        // The parametric EQ crossfades its own filter histories. Never sweep
        // semitone selectors or delay taps through intermediate pitches.
        if kind == Kind::Peq {
            *self = Self::new(*to);
            return;
        }
        match kind {
            // A lower safety ceiling must constrain the very next sample.
            Kind::Limiter => self.current[0] = self.current[0].min(to[0]),
            Kind::Pitch
            | Kind::Delay
            | Kind::Tape
            | Kind::Doubler
            | Kind::Concert
            | Kind::DualDelay => self.current[0] = to[0],
            Kind::StereoDelay => {
                self.current[0] = to[0];
                self.current[3] = to[3];
            }
            Kind::Voices => {
                for i in [0, 2, 4] {
                    self.current[i] = to[i];
                }
            }
            _ => {}
        }
        self.left = if self.current == *to {
            0
        } else {
            (rate / 200) as usize
        };
    }

    pub fn advance(&mut self, to: &Values, frames: usize) {
        if frames >= self.left {
            self.current = *to;
            self.left = 0;
        } else {
            let fraction = frames as f32 / self.left as f32;
            for (a, b) in self.current.iter_mut().zip(to) {
                *a += (*b - *a) * fraction;
            }
            self.left -= frames;
        }
    }
}

pub(super) fn gains(kind: Kind, p: &Values) -> Frame {
    match kind {
        Kind::Pan => {
            let pan = p[0] * 0.01;
            let g = db(p[1]);
            [g * (1. - pan.max(0.)), g * (1. + pan.min(0.))]
        }
        Kind::Volume => [p[0] * 0.01; 2],
        Kind::V30 | Kind::Speaker => [p[0] * 0.02; 2],
        _ => [db(p[0]); 2],
    }
}

pub(super) fn stereo(data: &mut [Frame], from: Frame, to: Frame) {
    if from == to {
        for x in data {
            x[0] *= to[0];
            x[1] *= to[1];
        }
    } else {
        let n = data.len() as f32;
        for (i, x) in data.iter_mut().enumerate() {
            let t = (i + 1) as f32 / n;
            for ch in 0..2 {
                x[ch] *= from[ch] + (to[ch] - from[ch]) * t;
            }
        }
    }
}
