//! File playback is clocked by the output device alone. No input stream,
//! guitar processor or monitor FIFO is needed to listen to a finished take.
use super::*;
use crate::dsp::{ramp, OutputLimiter};

pub(crate) struct Preview {
    output: LiveStream,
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
        let buffer = Duration::from_secs_f64(self.format.size as f64 / self.format.rate as f64);
        Ok(self.output._stream.is_none()
            || self.finished_at.get_or_insert_with(Instant::now).elapsed() >= buffer)
    }

    pub fn set_channel(&self, first: usize) {
        self.output.status.channel.store(first, Release);
    }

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
