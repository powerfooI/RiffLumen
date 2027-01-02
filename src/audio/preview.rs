//! File playback is clocked by the output device alone. No input stream,
//! guitar processor or monitor FIFO is needed to listen to a finished take.
use super::*;
use crate::dsp::{ramp, OutputLimiter};

pub(crate) struct Preview {
    output: LiveStream,
    #[cfg(not(windows))]
    slot: Slot<Renderer>,
    format: Format,
    finished_at: Option<Instant>,
    pub controls: Arc<Controls>,
    pub practice: Practice,
}

struct Renderer {
    player: Player,
    block: Vec<Frame>,
    limiter: OutputLimiter,
    master: f32,
}

impl Sink for Renderer {
    fn play(&mut self, data: &mut [f32], channels: usize, route: Route, ctl: &Controls) {
        data.fill(0.);
        let frames = data.len() / channels;
        let gain = f32::from_bits(ctl.gain.load(Relaxed));
        // Device callbacks may be larger or smaller than the requested block size.
        let mut index = 0;
        for chunk in data.chunks_mut(self.block.len() * channels) {
            let block = &mut self.block[..chunk.len() / channels];
            self.player.preview(block);
            ramp(block, self.master, gain);
            self.master = gain;
            if !block.as_flattened().iter().all(|x| x.is_finite()) {
                ctl.failed.store(true, Relaxed);
                return;
            }
            ctl.protect(block, |b| self.limiter.protect(b, gain));
            for (frame, sample) in chunk.chunks_exact_mut(channels).zip(block) {
                index += 1;
                route.write(frame, *sample, index as f32 / frames as f32);
            }
        }
    }
}

impl Preview {
    pub(crate) fn progress(&self) -> Option<(usize, usize)> {
        self.output._stream.as_ref()?;
        let n = self.output.status.generation.load(Relaxed);
        Some((n, n))
    }
    fn prepare(format: Format, controls: Controls, first: usize) -> (Self, Callback<Renderer>) {
        let (practice, player) = practice::pair(format.rate, format.size);
        let slot = Arc::new(AtomicCell::new(Some(Box::new(Renderer {
            player,
            block: vec![[0.; 2]; format.size],
            limiter: OutputLimiter::new(format.rate),
            master: 0.,
        }))));
        let cb = Callback::new(&slot, first);
        let output = LiveStream {
            _stream: None,
            status: cb.status.clone(),
        };
        (
            Self {
                output,
                #[cfg(not(windows))]
                slot,
                format,
                finished_at: None,
                controls: Arc::new(controls),
                practice,
            },
            cb,
        )
    }

    pub fn open(
        device: &Endpoint,
        first: usize,
        format: Format,
        controls: Controls,
    ) -> Result<Self> {
        format.validate()?;
        if first >= device.channels {
            return Err(crate::Diagnostic::InvalidOutput.into());
        }
        let (mut preview, cb) = Self::prepare(format, controls, first);
        preview.output = cb.open_output(device, format, &preview.controls)?;
        Ok(preview)
    }

    /// The player reaches EOF while it is still filling the last device buffer.
    /// Give that buffer time to play before releasing the stream on the UI thread.
    pub fn finished(&mut self) -> Result<bool> {
        self.practice.collect();
        if self.output.status.failed.load(Relaxed) || self.controls.failed.load(Relaxed) {
            return Err(crate::Diagnostic::StreamFailed.into());
        }
        if self.practice.take_read_error() {
            return Err(crate::Diagnostic::TrackRead.into());
        }
        if self.practice.playing() {
            self.finished_at = None;
            return Ok(false);
        }
        let frames = self.format.size;
        #[cfg(windows)]
        let frames = self.output._stream.as_ref().map_or(frames, |s| s.frames());
        let buffer = Duration::from_secs_f64(frames as f64 / self.format.rate as f64);
        Ok(self.output._stream.is_none()
            || self.finished_at.get_or_insert_with(Instant::now).elapsed() >= buffer)
    }

    pub fn set_channel(&self, first: usize) {
        self.output.status.channel.store(first, Release);
    }

    #[cfg(not(windows))]
    pub fn switch_output(&mut self, device: &Endpoint, first: usize) -> Result<()> {
        let next =
            Callback::new(&self.slot, PARK).open_output(device, self.format, &self.controls)?;
        self.output.status.handoff(&next.status, first)?;
        self.output = next;
        Ok(())
    }
}

#[cfg(any(test, feature = "offline-monitor"))]
pub struct PreviewDriver {
    output: Callback<Renderer>,
    controls: Arc<Controls>,
}

#[cfg(any(test, feature = "offline-monitor"))]
impl PreviewDriver {
    pub(crate) fn open(format: Format, controls: Controls) -> (Preview, Self) {
        let (preview, output) = Preview::prepare(format, controls, 0);
        let controls = preview.controls.clone();
        (preview, Self { output, controls })
    }

    pub fn render(&mut self, block: &mut [Frame]) {
        self.output
            .play(block.as_flattened_mut(), 2, &self.controls);
    }
}

/// User-triggered output-only channel identification. Never opens an input,
/// changes the transport, or boosts the test signal above -36 dBFS.
pub fn check_output(device: &Endpoint, pair: usize, format: Format, master_db: i32) -> Result<()> {
    let first = pair
        .checked_mul(2)
        .filter(|i| *i < device.channels)
        .ok_or(crate::Diagnostic::InvalidOutput)?;
    format.validate()?;
    let track = practice::Track::channel_check(format.rate, first + 1 < device.channels)?;
    let controls = Controls::default();
    controls.update(crate::dsp::db(master_db.clamp(-60, 0) as f32), false);
    let mut stream = Preview::open(device, first, format, controls)?;
    stream.practice.load(track)?;
    stream.practice.update(practice::Mix {
        track: 100,
        ..Default::default()
    });
    stream.practice.play(true);
    let deadline = Instant::now() + Duration::from_secs(3);
    while !stream.finished()? {
        if Instant::now() > deadline {
            return Err(crate::Diagnostic::StreamFailed.into());
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    Ok(())
}

#[cfg(test)]
mod channel_check_tests {
    use super::*;
    #[test]
    fn test_tone_is_quiet_sequential_and_stops_without_an_input() -> Result<()> {
        for rate in [44100, 48000, 96000] {
            let format = Format { rate, size: 128 };
            for stereo in [true, false] {
                let controls = Controls::default();
                controls.update(1., false);
                let (mut preview, mut driver) = PreviewDriver::open(format, controls);
                preview
                    .practice
                    .load(practice::Track::channel_check(rate, stereo)?)?;
                preview.practice.update(practice::Mix {
                    track: 100,
                    ..Default::default()
                });
                preview.practice.play(true);
                let mut buf = vec![[0.; 2]; (rate as usize + 128).next_multiple_of(128)];
                for block in buf.as_chunks_mut::<128>().0 {
                    driver.render(block);
                }
                let (left, right) = buf.split_at(rate as usize / 2);
                assert!(left.iter().any(|f| f[0].abs() > 0.014));
                assert!(buf.iter().flatten().all(|s| s.abs() <= 0.0151));
                if stereo {
                    assert!(right.iter().any(|f| f[1].abs() > 0.014));
                    assert!(left.iter().all(|f| f[1] == 0.) && right.iter().all(|f| f[0] == 0.));
                } else {
                    assert!(
                        left.iter().all(|f| f[0] == f[1]) && right.iter().all(|f| *f == [0.; 2])
                    );
                }
                assert!(preview.finished()?);
            }
        }
        Ok(())
    }
}
