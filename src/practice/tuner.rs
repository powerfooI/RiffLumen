//! Decimate on the audio thread; detect a single note using the cumulative
//! mean normalized difference (YIN) on the control thread.
use crate::Frame;
use rtrb::{Consumer, Producer, RingBuffer};
use std::collections::VecDeque;

#[derive(Debug, Clone, Copy)]
pub struct Note {
    pub hz: f32,
    pub midi: i16,
    pub cents: f32,
}
impl Note {
    pub fn name(self) -> String {
        const NOTES: [&str; 12] = [
            "C", "C♯", "D", "D♯", "E", "F", "F♯", "G", "G♯", "A", "A♯", "B",
        ];
        format!(
            "{}{}",
            NOTES[self.midi.rem_euclid(12) as usize],
            self.midi.div_euclid(12) - 1
        )
    }
}
pub struct Tuner {
    queue: Consumer<f32>,
    window: VecDeque<f32>,
    rate: f32,
    reference: f32,
    last: Option<Note>,
}
pub(super) struct Tap {
    tx: Producer<f32>,
    step: u32,
    count: u32,
    sum: f32,
}
pub(super) fn pair(rate: u32) -> (Tuner, Tap) {
    let (tx, queue) = RingBuffer::new(4096);
    let step = rate / 6000;
    (
        Tuner {
            queue,
            window: VecDeque::with_capacity(1024),
            rate: rate as f32 / step as f32,
            reference: 440.,
            last: None,
        },
        Tap {
            tx,
            step,
            count: 0,
            sum: 0.,
        },
    )
}
impl Tap {
    pub fn feed(&mut self, frames: &[Frame]) {
        for x in frames {
            self.sum += x[0];
            self.count += 1;
            if self.count == self.step {
                let _ = self.tx.push(self.sum / self.step as f32);
                self.count = 0;
                self.sum = 0.;
            }
        }
    }
}
impl Tuner {
    pub fn reference(&mut self, hz: f32) {
        if hz.is_finite() {
            self.reference = hz.clamp(400., 480.);
        }
    }
    /// Forget the previous analysis and drain samples captured before enabling the tuner.
    pub fn reset(&mut self) {
        if let Ok(chunk) = self.queue.read_chunk(self.queue.slots()) {
            chunk.commit_all();
        }
        self.window.clear();
        self.last = None;
    }

    pub fn read(&mut self) -> Option<Note> {
        if self.queue.is_empty() {
            return self.last;
        }
        while let Ok(v) = self.queue.pop() {
            if self.window.len() >= 768 {
                self.window.pop_front();
            }
            self.window.push_back(v);
        }
        if self.window.len() < 768 {
            return None;
        }
        let buf = self.window.make_contiguous();
        self.last = detect(buf, self.rate, self.reference);
        self.last
    }
}

fn detect(buf: &[f32], rate: f32, reference: f32) -> Option<Note> {
    if buf[512..].iter().map(|v| v * v).sum::<f32>() < 0.0000256 {
        return None;
    }
    let mut norm = [1.; 256];
    let mut sum = 0.;
    for lag in 1..norm.len() {
        let mut diff = 0.;
        for i in 0..512 {
            let d = buf[i] - buf[i + lag];
            diff += d * d;
        }
        sum += diff;
        norm[lag] = diff * lag as f32 / sum.max(1e-15);
        let k = lag - 1;
        if k >= 4 && norm[k] < 0.16 && norm[k - 1] > norm[k] && norm[k] <= norm[lag] {
            let curvature = norm[k - 1] + norm[lag] - 2. * norm[k];
            let adj = 0.5 * (norm[k - 1] - norm[lag]) / curvature.max(1e-12);
            let hz = rate / (k as f32 + adj);
            let key = 69. + 12. * (hz / reference).log2();
            return Some(Note {
                hz,
                midi: key.round() as i16,
                cents: 100. * (key - key.round()),
            });
        }
    }
    None
}
