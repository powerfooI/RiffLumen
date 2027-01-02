//! Synchronized DI and stereo reference. Only the explicitly selected input
//! is opened, at its existing hardware rate. No output or file handles.
use super::Endpoint;
#[cfg(not(windows))]
use super::{DeviceTrait, StreamTrait};
use crate::{Diagnostic, Frame, Result};
use std::{
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    time::{Duration, Instant},
};

/// Zero-based channel indices. A reference must not include the DI itself.
#[derive(Clone, Copy)]
pub struct Channels {
    pub dry: usize,
    pub left: usize,
    pub right: usize,
}

impl Channels {
    fn validate(self, count: usize) -> Result<()> {
        let Self { dry, left, right } = self;
        if dry.max(left).max(right) >= count || dry == left || dry == right || left == right {
            return Err("Select three distinct input channels".into());
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Progress {
    Waiting,
    Recording(u8),
    Analyzing,
}

pub struct Take {
    pub dry: Vec<Frame>,
    pub reference: Vec<Frame>,
}

struct Trigger {
    frames: Vec<[f32; 3]>,
    pos: usize,
    lead: usize,
    remaining: Option<usize>,
    warmup: usize,
    crossings: usize,
}

impl Trigger {
    fn new(rate: usize) -> Self {
        Self {
            frames: vec![[0.; 3]; rate * 15],
            pos: 0,
            lead: rate / 10,
            remaining: None,
            warmup: rate / 10,
            crossings: 0,
        }
    }

    fn push(&mut self, sample: [f32; 3]) -> bool {
        // Ignore startup transients and isolated clicks. Only the DI arms the
        // take. Keep 100 ms before the first sustained -50 dBFS crossing.
        if self.warmup > 0 {
            self.warmup -= 1;
            return false;
        }
        if self.remaining.is_none() {
            if sample[0].abs() < 0.00316228 {
                self.crossings = 0;
            } else {
                self.crossings += 1;
                if self.crossings == 4 {
                    self.remaining = Some(self.frames.len() - self.lead - 3);
                }
            }
        }
        self.frames[self.pos] = sample;
        self.pos = (self.pos + 1) % self.frames.len();
        if let Some(left) = &mut self.remaining {
            *left -= 1;
            return *left == 0;
        }
        false
    }

    fn take(mut self) -> Take {
        self.frames.rotate_left(self.pos);
        let (dry, reference) = self
            .frames
            .into_iter()
            .map(|[x, l, r]| ([x, x], [l, r]))
            .unzip();
        Take { dry, reference }
    }
}

/// Wait at most 60 seconds for a pluck, then finish a 15 second take.
/// The caller can cancel at any time. Run on a worker, never a UI thread.
pub fn capture(
    endpoint: &Endpoint,
    rate: u32,
    channels: Channels,
    cancel: &AtomicBool,
    mut status: impl FnMut(Progress),
) -> Result<Take> {
    if cancel.load(Ordering::Relaxed) {
        return Err("Capture cancelled".into());
    }
    channels.validate(endpoint.channels)?;
    if !(32000..=192000).contains(&rate) {
        return Err(Diagnostic::ReferenceFormat.into());
    }
    #[cfg(not(windows))]
    let config = endpoint.device.default_input_config()?;
    #[cfg(not(windows))]
    if config.sample_rate() != rate
        || usize::from(config.channels()) != endpoint.channels
        || config.sample_format() != cpal::SampleFormat::F32
    {
        return Err(Diagnostic::ReferenceFormat.into());
    }
    let count = endpoint.channels;
    let (mut tx, mut rx) = rtrb::RingBuffer::<[f32; 3]>::new(rate as usize / 2);
    let failed = Arc::new(AtomicBool::new(false));
    let overflow = failed.clone();
    #[cfg(not(windows))]
    let error = failed.clone();
    let mut trigger = Trigger::new(rate as usize);
    let mut receive = move |input: &[f32]| {
        let data = input.chunks_exact(count);
        let Ok(mut block) = tx.write_chunk(data.len()) else {
            overflow.store(true, Ordering::Relaxed);
            return;
        };
        let (a, b) = block.as_mut_slices();
        for (dest, frame) in a.iter_mut().chain(b).zip(data) {
            *dest = [
                frame[channels.dry],
                frame[channels.left],
                frame[channels.right],
            ];
        }
        block.commit_all();
    };
    #[cfg(not(windows))]
    let stream = endpoint.device.build_input_stream(
        config.config(),
        move |input: &[f32], _| receive(input),
        move |e| {
            if e.kind() != cpal::ErrorKind::RealtimeDenied {
                error.store(true, Ordering::Relaxed);
            }
        },
        None,
    )?;
    if cancel.load(Ordering::Relaxed) {
        return Err("Capture cancelled".into());
    }
    #[cfg(not(windows))]
    stream.play()?;
    #[cfg(windows)]
    let stream = super::asio::capture(endpoint, rate, failed.clone(), move |data| receive(data))?;
    status(Progress::Waiting);
    let mut deadline = Instant::now() + Duration::from_secs(60);
    loop {
        if failed.load(Ordering::Relaxed) {
            return Err(Diagnostic::ReferenceInterrupted.into());
        }
        if cancel.load(Ordering::Relaxed) {
            return Err("Capture cancelled".into());
        }
        if Instant::now() >= deadline {
            return Err(Diagnostic::ReferenceTimeout.into());
        }
        let available = rx.slots();
        for _ in 0..available {
            let frame = rx.pop()?;
            if !frame.iter().all(|x| x.is_finite()) {
                return Err("Invalid input sample".into());
            }
            let waiting = trigger.remaining.is_none();
            if trigger.push(frame) {
                drop(stream);
                if failed.load(Ordering::Relaxed) {
                    return Err(Diagnostic::ReferenceInterrupted.into());
                }
                status(Progress::Analyzing);
                return Ok(trigger.take());
            }
            if waiting && trigger.remaining.is_some() {
                deadline = Instant::now() + Duration::from_secs(18);
                status(Progress::Recording(15));
            } else if let Some(left) = trigger.remaining {
                if left.is_multiple_of(rate as usize) {
                    status(Progress::Recording((left / rate as usize) as u8));
                }
            }
        }
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_transient_and_channel_order_after_arbitrary_wait() {
        let mut t = Trigger::new(100);
        for _ in 0..3100 {
            assert!(!t.push([0.001, 0.8, 0.5]));
        }
        for i in 0..1490 {
            assert_eq!(t.push([0.1, -0.2, 0.3]), i == 1489);
        }
        let take = t.take();
        assert_eq!(take.dry.len(), 1500);
        assert_eq!(take.dry[9], [0.001; 2]);
        assert_eq!(take.dry[10], [0.1; 2]);
        assert_eq!(take.reference[10], [-0.2, 0.3]);
        assert_eq!(take.reference.len(), take.dry.len());
    }

    #[test]
    fn startup_noise_or_a_single_click_does_not_arm_the_take() {
        let mut t = Trigger::new(48000);
        for _ in 0..4800 {
            t.push([0.4; 3]);
        }
        for _ in 0..64 {
            t.push([0.2; 3]);
            t.push([0., 0.9, 0.1]);
        }
        assert!(t.remaining.is_none());
        for _ in 0..4 {
            t.push([0.02; 3]);
        }
        assert!(t.remaining.is_some());
    }

    #[test]
    fn rejects_missing_or_overlapping_inputs() {
        let c = Channels {
            dry: 6,
            left: 0,
            right: 1,
        };
        assert!(c.validate(8).is_ok());
        assert!(c.validate(6).is_err());
        assert!(Channels { dry: 1, ..c }.validate(8).is_err());
        assert!(Channels { right: 0, ..c }.validate(8).is_err());
    }
}
