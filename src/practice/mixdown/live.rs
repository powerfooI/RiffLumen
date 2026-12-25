//! Bounded read-ahead for auditioning the original synchronized files.
//! Only the reader thread touches WAVs. The player owns a sliding window
//! spanning the full ±500 ms alignment range, independent of take length.
use super::{Frame, Mixdown, Path, Result, Sources};
use rtrb::{Consumer, RingBuffer};
use std::{
    sync::{
        atomic::{AtomicU64, Ordering::Relaxed},
        Arc,
    },
    thread,
    time::Duration,
};

type Sample = [f32; 6];
const PAGE: usize = 512;

#[derive(Clone)]
pub struct Faders {
    packet: Arc<AtomicU64>,
    rate: u32,
}
impl Faders {
    pub fn update(&self, mix: &Mixdown) {
        let gains: [u8; 4] = std::array::from_fn(|i| (mix.gain(i) * 100.).round() as u8);
        let offset = (mix.offset_ms.clamp(-500., 500.) * self.rate as f32 / 1000.).round() as i32;
        let packet = u32::from_le_bytes(gains) as u64 | ((offset as u64) << 32);
        self.packet.store(packet, Relaxed);
    }
    fn load(&self) -> ([f32; 4], i32) {
        let packet = self.packet.load(Relaxed);
        (
            (packet as u32).to_le_bytes().map(|x| x as f32 * 0.01),
            (packet >> 32) as i32,
        )
    }
}
pub struct LiveMix {
    faders: Faders,
    last: ([f32; 4], i32),
    frames: Consumer<Sample>,
    window: Vec<Sample>,
    loaded: usize,
    ahead: usize,
    len: usize,
    position: f64,
}

impl LiveMix {
    /// Prime the first window on a preparation worker. An abandoned
    /// consumer stops the producer even while playback is paused.
    pub fn prepare(dry: &Path, mix: &Mixdown) -> Result<(Self, Faders)> {
        let mut input = Sources::new(dry)?;
        let rate = input.rate;
        let len = input.len as usize;
        let ahead = (rate as usize).div_ceil(2);
        let mut window = vec![[0.; 6]; len.min(2 * ahead + 2 + PAGE)];
        let loaded = (ahead + 2).min(len);
        for frame in &mut window[..loaded] {
            *frame = input.next(true)?;
        }
        let (mut tx, frames) = RingBuffer::new((rate as usize / 5).min(len - loaded).max(1));
        let prime = (len - loaded).min(tx.slots());
        for _ in 0..prime {
            tx.push(input.next(true)?).expect("priming within capacity");
        }
        if len > loaded + prime {
            thread::Builder::new()
                .name("take-read-ahead".into())
                .spawn(move || {
                    // Publish a page at a time instead of touching the producer
                    // cursor for every frame. The ring holds 200 ms of audio.
                    let mut left = len - loaded - prime;
                    while left > 0 {
                        if tx.is_abandoned() {
                            return;
                        }
                        let n = left.min(PAGE);
                        let Ok(mut page) = tx.write_chunk(n) else {
                            thread::sleep(Duration::from_millis(10));
                            continue;
                        };
                        let (first, second) = page.as_mut_slices();
                        for dest in first.iter_mut().chain(second) {
                            let Ok(frame) = input.next(true) else { return };
                            *dest = frame;
                        }
                        page.commit_all();
                        left -= n;
                    }
                })?;
        }
        let faders = Faders {
            packet: Arc::new(AtomicU64::new(0)),
            rate,
        };
        faders.update(mix);
        Ok((
            Self {
                last: faders.load(),
                faders: faders.clone(),
                frames,
                window,
                loaded,
                ahead,
                len,
                position: 0.,
            },
            faders,
        ))
    }
    fn sample(&self, index: usize, g: [f32; 4], offset: i32) -> Frame {
        let [_, _, _, left, right, beat] = self.window[index % self.window.len()];
        let source = index.wrapping_add_signed(offset as isize);
        let [dry, l, r, ..] = if source < self.len {
            self.window[source % self.window.len()]
        } else {
            [0.; 6]
        };
        let mono = dry * g[0] + beat * g[3];
        [
            mono + l * g[1] + left * g[2],
            mono + r * g[1] + right * g[2],
        ]
    }
    pub(in crate::practice) fn seconds(&self) -> f32 {
        (self.position / self.faders.rate as f64) as f32
    }
    /// Return false at EOF. A late disk read holds source time rather
    /// than skipping frames. Gain and alignment changes crossfade in one block.
    pub(in crate::practice) fn render(
        &mut self,
        out: &mut [Frame],
        rate: u32,
    ) -> std::result::Result<bool, ()> {
        let (g, offset) = self.faders.load();
        let (old, from) = self.last;
        let changed = self.last != (g, offset);
        let step = self.faders.rate as f64 / rate as f64;
        let inv = 1. / out.len() as f32;
        for (i, dest) in out.iter_mut().enumerate() {
            let index = self.position as usize;
            if index >= self.len {
                return Ok(false);
            }
            let end = (index + self.ahead + 2).min(self.len);
            while self.loaded < end {
                // One cursor publication per page. The extra page in the
                // window keeps the oldest negative offset alive across wrap.
                let slot = self.loaded % self.window.len();
                let count = PAGE
                    .min(self.len - self.loaded)
                    .min(self.window.len() - slot);
                let (read, _) = self
                    .frames
                    .pop_partial_slice(&mut self.window[slot..slot + count]);
                if read.is_empty() {
                    if self.frames.is_abandoned() && self.frames.is_empty() {
                        return Err(());
                    }
                    return Ok(true);
                }
                self.loaded += read.len();
            }
            let fade = (i + 1) as f32 * inv;
            let at = |pos| {
                let new = self.sample(pos, g, offset);
                if !changed {
                    new
                } else {
                    lerp(self.sample(pos, old, from), new, fade)
                }
            };
            let a = at(index);
            *dest = if step == 1. {
                a
            } else {
                lerp(
                    a,
                    at((index + 1).min(self.len - 1)),
                    self.position.fract() as f32,
                )
            };
            self.position += step;
        }
        self.last = (g, offset);
        Ok(self.position < self.len as f64)
    }
}
fn lerp(a: Frame, b: Frame, t: f32) -> Frame {
    [a[0] + t * (b[0] - a[0]), a[1] + t * (b[1] - a[1])]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::practice::record;

    #[test]
    fn live_changes_ramp_to_the_new_gain_and_preserve_position() -> Result<()> {
        let home = tempfile::tempdir()?;
        let (mut recorder, mut tx) = record::pair(48000);
        let take = recorder.start_with_layers(home.path(), true)?;
        tx.send(
            &[[0.5; 2]; 512],
            &[[0.1, 0.2]; 512],
            &[[0.2; 2]; 512],
            &[[0.05; 2]; 512],
        );
        recorder.stop()?;
        let mut mix = Mixdown::default();
        let (mut live, controls) = LiveMix::prepare(&take.dry, &mix)?;
        let mut out = [[0.; 2]; 128];
        assert_eq!(live.render(&mut out, 48000), Ok(true));
        assert_eq!(out[0], [0.3, 0.4]);
        mix.mute[1] = true;
        mix.solo[2] = true;
        mix.levels[2] = 50;
        controls.update(&mix);
        assert_eq!(live.render(&mut out, 48000), Ok(true));
        assert!(out[0][0] > 0.29 && out[0][1] > 0.39);
        assert!(out.windows(2).all(|w| w[0][0] > w[1][0]));
        for x in out[127] {
            assert!((x - 0.1).abs() < 1e-6)
        }
        mix.mute[2] = true;
        controls.update(&mix);
        assert_eq!(live.render(&mut out, 24000), Ok(false));
        assert_eq!(out[127], [0., 0.]);
        assert!((live.seconds() - 512. / 48000.).abs() < 1e-6);
        Ok(())
    }
    #[test]
    fn live_alignment_matches_export_across_the_rolling_window() -> Result<()> {
        let home = tempfile::tempdir()?;
        let (mut recorder, mut tx) = record::pair(8000);
        let take = recorder.start_with_layers(home.path(), true)?;
        for i in 0..120 {
            let x = i as f32 * 0.001;
            tx.send(
                &[[0.1; 2]; 128],
                &[[x, -x]; 128],
                &[[0.11, 0.12]; 128],
                &[[0.05; 2]; 128],
            );
        }
        assert_eq!(recorder.stop()?, 120 * 128);
        for offset_ms in [-500., 0., 500.] {
            let mix = Mixdown {
                offset_ms,
                mute: [false; 4],
                ..Default::default()
            };
            let (mut live, _) = LiveMix::prepare(&take.dry, &mix)?;
            let files = mix.render(&take.dry, home.path(), false)?;
            let mut expected = hound::WavReader::open(files.path().join("Mix.wav"))?;
            let mut samples = expected.samples::<f32>();
            let deadline = std::time::Instant::now() + Duration::from_secs(3);
            for i in 0..120 {
                let mut out = [[0.; 2]; 128];
                while live.frames.slots() < 128 && live.len - live.loaded >= 128 {
                    assert!(std::time::Instant::now() < deadline);
                    thread::sleep(Duration::from_millis(1));
                }
                assert_eq!(live.render(&mut out, 8000), Ok(i < 119));
                for &sample in out.as_flattened() {
                    assert!((sample - samples.next().unwrap()?).abs() < 1e-6);
                }
            }
            assert!(samples.next().is_none());
        }
        Ok(())
    }
}
