//! Adapter between variable host callbacks and the fixed partition size of
//! NAM/IR presets. Both dry and wet paths carry the reported 64-frame delay.
use rifflumen::{
    dsp::db,
    library::{self, PLUGIN_SLOTS as SLOTS},
    preset::{factory, Kind, Pedal, Preset, FACTORY},
    Format, Frame, Rack, Result,
};
use std::path::Path;

pub const SIZE: usize = 64;
pub const COUNT: usize = FACTORY.len() + SLOTS;
pub struct Mix {
    pub rig: usize,
    pub input: f32,
    pub level: f32,
    pub wet: f32,
    pub tone: i16,
    pub delay: i16,
    pub reverb: i16,
    pub bypass: bool,
}

pub struct Processor {
    rigs: Vec<Rack>,
    current: Option<usize>,
    post: Rack,
    buffer: [Frame; SIZE],
    index: usize,
    wet: f32,
    gain: f32,
    input: f32,
    tail: u32,
}

impl Processor {
    pub fn prepare(rate: u32, dir: &Path) -> Result<Self> {
        let fmt = Format { rate, size: SIZE };
        let mut rigs = Vec::with_capacity(COUNT);
        for i in 0..FACTORY.len() {
            rigs.push(Rack::prepare(&factory(i), fmt)?);
        }
        // Numbered user slots are opt-in. No directory scan and no disk reads
        // from the processing callback, including during host automation.
        for i in 1..=SLOTS {
            let file = dir.join(format!("{i}.json"));
            let user = library::load(&file).and_then(|p| Rack::prepare(&p, fmt));
            rigs.push(match user {
                Ok(rack) => rack,
                Err(e) => {
                    if file.exists() {
                        eprintln!("RiffLumen slot {i}: {e}");
                    }
                    Rack::prepare(&Preset::empty("Empty"), fmt)?
                }
            });
        }
        let mut bus = Preset::empty("Host controls");
        bus.lanes[0] = vec![
            Pedal::new(Kind::Tilt),
            Pedal::new(Kind::Tape).with(&[375, 30, 0]),
            Pedal::new(Kind::Reverb).with(&[60, 50, 0]),
        ];
        let post = Rack::prepare(&bus, fmt)?;
        let tail = (SIZE + rigs.iter().map(Rack::tail).max().unwrap_or(0) + post.tail()) as u32;
        Ok(Self {
            rigs,
            current: None,
            post,
            buffer: [[0.; 2]; SIZE],
            index: 0,
            wet: 1.,
            gain: 1.,
            input: 1.,
            tail,
        })
    }
    pub fn tail(&self) -> u32 {
        self.tail
    }
    pub fn reset(&mut self) {
        if let Some(i) = self.current.take() {
            self.rigs[i].reset();
        }
        self.post.reset();
        self.index = 0;
        self.buffer.fill([0.; 2]);
    }
    fn render(&mut self, mix: &Mix) {
        let dry = self.buffer;
        let input = db(mix.input);
        let level = if mix.bypass { 1. } else { db(mix.level) };
        let wet = if mix.bypass { 0. } else { mix.wet };
        if self.current.is_none() {
            self.gain = level;
            self.input = input;
            self.wet = wet;
        }
        for (i, x) in self.buffer.iter_mut().enumerate() {
            let trim = self.input + (input - self.input) * (i + 1) as f32 / SIZE as f32;
            x[0] *= trim;
            x[1] *= trim;
        }
        let previous = self.current.replace(mix.rig);
        if let Some(old) = previous.filter(|&i| i != mix.rig) {
            let mut last = self.buffer;
            self.rigs[old].process(&mut last);
            self.rigs[old].reset();
            self.rigs[mix.rig].process(&mut self.buffer);
            for (i, (x, y)) in self.buffer.iter_mut().zip(last).enumerate() {
                let t = (i + 1) as f32 / SIZE as f32;
                for c in 0..2 {
                    x[c] = x[c] * t + y[c] * (1. - t);
                }
            }
        } else {
            self.rigs[mix.rig].process(&mut self.buffer);
        }
        self.post.set_value(0, 0, 0, mix.tone);
        self.post.set_value(0, 1, 2, mix.delay);
        self.post.set_value(0, 2, 2, mix.reverb);
        self.post.process(&mut self.buffer);
        for (i, (x, clean)) in self.buffer.iter_mut().zip(dry).enumerate() {
            let t = (i + 1) as f32 / SIZE as f32;
            let w = self.wet + (wet - self.wet) * t;
            let g = self.gain + (level - self.gain) * t;
            for c in 0..2 {
                let sample = (clean[c] * (1. - w) + x[c] * w) * g;
                x[c] = if sample.is_finite() { sample } else { 0. };
            }
        }
        self.input = input;
        self.wet = wet;
        self.gain = level;
    }
    #[inline]
    fn tick(&mut self, frame: Frame, mix: &Mix) -> Frame {
        let out = std::mem::replace(
            &mut self.buffer[self.index],
            frame.map(|v| if v.is_finite() { v } else { 0. }),
        );
        self.index += 1;
        if self.index == SIZE {
            self.render(mix);
            self.index = 0;
        }
        out
    }
    pub fn process(&mut self, channels: &mut [&mut [f32]], mix: &Mix) {
        match channels {
            [mono] => {
                for x in mono.iter_mut() {
                    let [l, r] = self.tick([*x; 2], mix);
                    *x = 0.5 * (l + r);
                }
            }
            [left, right] => {
                for (l, r) in left.iter_mut().zip(right.iter_mut()) {
                    [*l, *r] = self.tick([*l, *r], mix);
                }
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn host_splits_and_bypass_keep_exact_latency_and_reset_silences_history() {
        let mut engine = Processor::prepare(48000, Path::new("unused-test-slots")).unwrap();
        let mix = Mix {
            rig: 4,
            input: 5.,
            level: -6.,
            wet: 1.,
            tone: 40,
            delay: 30,
            reverb: 48,
            bypass: true,
        };
        let mut signal = [0.; 257];
        signal[35] = 0.25;
        for chunk in signal.chunks_mut(37) {
            engine.process(&mut [chunk], &mix);
        }
        assert_eq!(signal[35 + SIZE], 0.25);
        assert_eq!(signal.iter().filter(|&&v| v != 0.).count(), 1);
        engine.reset();
        let mut silence = vec![0.; 48000];
        engine.process(
            &mut [&mut silence],
            &Mix {
                bypass: false,
                ..mix
            },
        );
        assert!(silence.iter().all(|&x| x == 0.));
    }
}
