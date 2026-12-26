//! Controls around a single measured operating point. The model already
//! includes the original voicing. Only apply differences from that setting.
use super::{automation::Values, db, rig::Pick, Frame, Kind, Pedal};
use crate::strike::Peak;

pub(super) struct Controls {
    drive: bool,
    trim: f32,
    pick: Option<Pick>,
    eq: [Option<Peak>; 4],
    last: [f32; 4],
}

impl Controls {
    pub fn new(rate: u32, pedal: &Pedal) -> Self {
        Self {
            drive: pedal.kind == Kind::GreenDrive,
            trim: db(pedal.capture.expect("captured pedal").input_db as f32),
            pick: pedal.pick_response.then(|| Pick::new(rate)),
            eq: Default::default(),
            last: [0.; 4],
        }
    }

    pub fn reset(&mut self, rate: u32) {
        self.eq = Default::default();
        self.last = [0.; 4];
        if self.pick.is_some() {
            self.pick = Some(Pick::new(rate));
        }
    }

    pub fn gains(&self, p: &Values) -> (f32, f32) {
        if self.drive {
            // Match the relative drive curve of the built-in Green Drive.
            (
                self.trim * (1. + (42. / 4.6) * (p[0] * 0.01).powi(2)),
                p[2] / 60.,
            )
        } else {
            (
                self.trim * db((p[0] - 50.) * 0.36) * (p[0] / 5.).min(1.),
                p[2] / 50.,
            )
        }
    }

    pub fn pick(&mut self, mono: &mut [f32], dry: &[Frame]) {
        if let Some(pick) = &mut self.pick {
            for (x, frame) in mono.iter_mut().zip(dry) {
                *x *= pick.drive(0.5 * (frame[0] + frame[1]));
            }
        }
    }

    fn offsets(&self, p: &Values) -> [f32; 4] {
        if self.drive {
            [0., 0., (p[1] - 80.) * 0.15, 0.]
        } else {
            [
                (p[3] - 50.) * 0.17,
                (p[4] - 30.) * 0.16,
                (p[5] - 50.) * 0.14,
                (p[1] - 60.) * 0.12,
            ]
        }
    }

    fn filter(&mut self, data: &mut [f32], rate: f32, next: [f32; 4]) {
        if next != self.last {
            for (i, (hz, q)) in [(118., 0.74), (678., 0.63), (2150., 0.75), (4080., 0.9)]
                .into_iter()
                .enumerate()
            {
                if next[i] == self.last[i] {
                    continue;
                }
                if next[i] == 0. {
                    self.eq[i] = None;
                } else {
                    let filter = Peak::new(rate, hz, q, next[i]);
                    if let Some(old) = &mut self.eq[i] {
                        old.retune(&filter);
                    } else {
                        self.eq[i] = Some(filter);
                    }
                }
            }
            self.last = next;
        }
        for filter in self.eq.iter_mut().flatten() {
            for x in &mut *data {
                *x = filter.tick(*x);
            }
        }
    }

    pub fn tone(&mut self, data: &mut [f32], rate: f32, from: &Values, to: &Values, ramp: usize) {
        let start = self.offsets(from);
        let end = self.offsets(to);
        if ramp == 0 || start == end {
            self.filter(data, rate, end);
            return;
        }
        // Keep the 5 ms automation ramp independent of the model block size.
        let mut remaining = ramp;
        let mut rest = data;
        while remaining > 8 {
            let (chunk, tail) = rest.split_at_mut(8);
            remaining -= 8;
            let t = 1. - remaining as f32 / ramp as f32;
            self.filter(
                chunk,
                rate,
                std::array::from_fn(|i| start[i] + (end[i] - start[i]) * t),
            );
            rest = tail;
        }
        self.filter(rest, rate, end);
    }
}
