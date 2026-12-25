//! Long files are decoded once into an anonymous, seekable PCM spool. Only
//! the decoder, offline loudness job and read-ahead worker touch the file.
use super::{Frame, Result, Shared};
use rtrb::{Consumer, Producer, RingBuffer};
use std::{
    fs::File,
    io::{Read, Seek, SeekFrom, Write},
    sync::{Arc, Mutex},
    thread,
    time::Duration,
};

const PAGE: usize = 65_536;
pub(super) fn next_boundary(pos: usize) -> usize {
    (pos / PAGE + 1) * PAGE
}
const RESIDENT: usize = 4 * PAGE;
// WSOLA reads up to a 28 ms hop + 12 ms overlap at 2x pitch, plus
// 16 ms of alignment search. Cover both directions even at 192 kHz.
const GUARD: usize = 24_576;
const SLOTS: usize = 4;
const EMPTY: usize = usize::MAX;

#[derive(Default)]
pub(super) struct Decoder {
    data: Vec<Frame>,
    spool: Option<File>,
    written: usize,
}

impl Decoder {
    pub fn len(&self) -> usize {
        self.written + self.data.len()
    }

    pub fn push(&mut self, frame: Frame) -> Result<()> {
        if self.data.len() == RESIDENT || (self.spool.is_some() && self.data.len() == PAGE) {
            if self.spool.is_none() {
                self.spool = Some(tempfile::tempfile()?);
            }
            self.flush()?;
        }
        self.data.push(frame);
        Ok(())
    }

    fn flush(&mut self) -> Result<()> {
        if let Some(file) = &mut self.spool {
            file.write_all(bytemuck::cast_slice(&self.data))?;
            self.written += self.data.len();
            self.data.clear();
        }
        Ok(())
    }

    pub fn finish(mut self, rate: u32, reamp: bool) -> Result<super::Track> {
        self.flush()?;
        let len = self.len();
        if len == 0 {
            return Err("No decodable audio".into());
        }
        let width = len.div_ceil(1024);
        let peak = |chunk: &[Frame]| {
            chunk
                .iter()
                .fold(0_f32, |v, [l, r]| v.max(l.abs()).max(r.abs()))
        };
        let (samples, peaks) = if let Some(mut file) = self.spool {
            // Reuse the decode scratch for the same exact waveform bins as
            // short tracks. Compressed files need not advertise a duration.
            file.rewind()?;
            let mut peaks = Vec::with_capacity(1024);
            for start in (0..len).step_by(width) {
                self.data.resize(width.min(len - start), [0.; 2]);
                file.read_exact(bytemuck::cast_slice_mut(&mut self.data))?;
                peaks.push(peak(&self.data));
            }
            (Samples::Disk(Mutex::new(file)), peaks)
        } else {
            let peaks = self.data.chunks(width).map(peak).collect();
            (Samples::Memory(self.data), peaks)
        };
        Ok(super::Track {
            samples: Arc::new(samples),
            len,
            peaks: peaks.into(),
            rate,
            reamp,
        })
    }
}

pub(super) enum Samples {
    Memory(Vec<Frame>),
    Disk(Mutex<File>),
}

impl Samples {
    pub fn read(&self, start: usize, out: &mut [Frame]) -> Result<()> {
        match self {
            Self::Memory(data) => out.copy_from_slice(&data[start..start + out.len()]),
            Self::Disk(file) => {
                let mut file = file.lock().map_err(|_| "Track cache unavailable")?;
                file.seek(SeekFrom::Start((start * size_of::<Frame>()) as u64))?;
                file.read_exact(bytemuck::cast_slice_mut(out))?;
            }
        }
        Ok(())
    }
}

// Keep region-relative indices in the stretcher. Changing pages must not
// restart a grain, change its fractional phase or affect loop boundaries.
pub(super) struct Window<'a> {
    pub data: &'a [Frame],
    pub base: usize,
    pub start: usize,
    pub len: usize,
}
impl std::ops::Index<usize> for Window<'_> {
    type Output = Frame;
    fn index(&self, i: usize) -> &Frame {
        &self.data[self.start + i - self.base]
    }
}

struct Page {
    id: usize,
    data: Vec<Frame>,
}

impl Page {
    fn base(&self) -> usize {
        (self.id * PAGE).saturating_sub(GUARD)
    }

    fn fill(&mut self, samples: &Samples, len: usize) -> Result<()> {
        let start = self.base();
        let end = len.min((self.id + 1) * PAGE + GUARD);
        self.data.resize(end - start, [0.; 2]);
        samples.read(start, &mut self.data)
    }
}

pub(super) struct Stream {
    // Each slot is either resident or on its way through the two queues.
    // No allocation, reclamation, locking or file access on the audio thread.
    slots: [(usize, Option<Page>); SLOTS],
    request: Producer<Page>,
    ready: Consumer<Page>,
}

impl Stream {
    pub fn new(
        samples: Arc<Samples>,
        len: usize,
        state: &Arc<Shared>,
    ) -> Result<(Self, thread::Thread)> {
        let (request, mut jobs) = RingBuffer::<Page>::new(SLOTS);
        let (mut done, ready) = RingBuffer::new(SLOTS);
        let mut slots = std::array::from_fn(|_| {
            (
                EMPTY,
                Some(Page {
                    id: EMPTY,
                    data: Vec::with_capacity(PAGE + 2 * GUARD),
                }),
            )
        });
        // A freshly selected track can play immediately.
        slots[0].0 = 0;
        let first = slots[0].1.as_mut().unwrap();
        first.id = 0;
        first.fill(&samples, len)?;
        let state = Arc::downgrade(state);
        let worker = thread::Builder::new()
            .name("track-read".into())
            .spawn(move || {
                while !jobs.is_abandoned() {
                    if let Ok(mut page) = jobs.pop() {
                        if page.fill(&samples, len).is_err() || done.push(page).is_err() {
                            break;
                        }
                    } else {
                        // Play wakes the reader from the control thread. The
                        // callback only ever submits pages to the queue.
                        let playing = state
                            .upgrade()
                            .is_some_and(|s| s.playing.load(std::sync::atomic::Ordering::Acquire));
                        thread::park_timeout(Duration::from_millis(if playing { 8 } else { 250 }));
                    }
                }
            })?;
        Ok((
            Self {
                slots,
                request,
                ready,
            },
            worker.thread().clone(),
        ))
    }

    pub fn failed(&self) -> bool {
        self.ready.is_abandoned()
    }

    pub fn window(
        &mut self,
        pos: usize,
        start: usize,
        end: usize,
        repeat: bool,
    ) -> Option<Window<'_>> {
        while let Ok(page) = self.ready.pop() {
            let slot = self.slots.iter_mut().find(|s| s.0 == page.id).unwrap();
            slot.1 = Some(page);
        }
        let current = pos / PAGE;
        let next = |id: usize| if (id + 1) * PAGE < end { id + 1 } else { EMPTY };
        let first = start / PAGE;
        // Pin both sides of an A/B wrap, including a loop starting just
        // before a page boundary.
        let wanted = [
            current,
            next(current),
            if repeat { first } else { EMPTY },
            if repeat { next(first) } else { EMPTY },
        ];
        for id in wanted {
            if id == EMPTY || self.slots.iter().any(|s| s.0 == id) {
                continue;
            }
            let Some((tag, slot)) = self
                .slots
                .iter_mut()
                // EMPTY also pads the non-looping request. It never pins a slot.
                .find(|s| s.1.is_some() && (s.0 == EMPTY || !wanted.contains(&s.0)))
            else {
                break;
            };
            let mut page = slot.take().unwrap();
            page.id = id;
            // At most SLOTS pages exist, so a local page guarantees space.
            if let Err(rtrb::PushError::Full(page)) = self.request.push(page) {
                *tag = EMPTY;
                *slot = Some(page);
                break;
            }
            *tag = id;
        }
        let page = self.slots.iter().find(|s| s.0 == current)?.1.as_ref()?;
        Some(Window {
            data: &page.data,
            base: page.base(),
            start,
            len: end - start,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::practice::{pair, Mix, Track};
    use std::time::Instant;

    fn data(len: usize) -> Vec<Frame> {
        (0..len)
            .map(|n| [(n % 149) as f32 / 150., -(n as f32) / len as f32])
            .collect()
    }

    #[test]
    fn long_files_preserve_samples_and_waveform_without_retaining_the_song() {
        let src = data(RESIDENT + PAGE + 123);
        let mut decoder = Decoder::default();
        for &frame in &src {
            decoder.push(frame).unwrap();
            assert!(decoder.data.capacity() <= RESIDENT);
        }
        let track = decoder.finish(48000, false).unwrap();
        assert!(matches!(&*track.samples, Samples::Disk(_)));
        assert_eq!(track.len, src.len());
        let mut decoded = vec![[0.; 2]; src.len()];
        track.samples.read(0, &mut decoded).unwrap();
        assert_eq!(decoded, src);
        let waveform: Vec<_> = src
            .chunks(src.len().div_ceil(1024))
            .map(|c| c.iter().flatten().map(|v| v.abs()).fold(0., f32::max))
            .collect();
        assert_eq!(track.waveform(), waveform);
    }

    #[test]
    fn ordinary_playback_prefetches_before_the_first_boundary() {
        let (mut ctl, mut player) = pair(48000, 128);
        ctl.load(Track::from_samples(data(RESIDENT + PAGE), 48000, false))
            .unwrap();
        ctl.play(true);
        player.before(&mut [[0.; 2]; 128]);
        let Some(super::super::Playback::File {
            stream: Some(stream),
            ..
        }) = player.track.as_deref_mut()
        else {
            panic!("expected a paged track")
        };
        assert!(
            stream.slots.iter().any(|(id, _)| *id == 1),
            "second page was never requested"
        );
        let deadline = Instant::now() + Duration::from_secs(3);
        while !stream
            .slots
            .iter()
            .any(|(id, data)| *id == 1 && data.is_some())
        {
            assert!(Instant::now() < deadline);
            thread::sleep(Duration::from_millis(2));
            stream.window(PAGE - 1, 0, RESIDENT + PAGE, false);
        }
        assert!(stream.window(PAGE, 0, RESIDENT + PAGE, false).is_some());
        assert!(stream.slots.iter().any(|(id, _)| *id == 2));
    }

    #[test]
    fn cold_seek_reamp_holds_position_and_never_passes_live_input() {
        let (mut ctl, mut player) = pair(48000, 128);
        let samples = data(RESIDENT + PAGE);
        let track = Track::from_samples(samples.clone(), 48000, true);
        ctl.load(track).unwrap();
        ctl.seek(6.);
        ctl.play(true);
        let mut block = [[1.; 2]; 128];
        player.before(&mut block);
        assert_eq!(block, [[0.; 2]; 128]);
        assert_eq!(ctl.position(), 6.);
        let deadline = Instant::now() + Duration::from_secs(3);
        while ctl.position() == 6. {
            assert!(Instant::now() < deadline && !ctl.take_read_error());
            thread::sleep(Duration::from_millis(2));
            block.fill([1.; 2]);
            player.before(&mut block);
        }
        assert_eq!(block, &samples[288000..288128]);
    }

    #[test]
    fn loop_and_time_stretch_cross_pages_exactly_like_resident_audio() {
        let rate = 192000;
        let samples = data(PAGE * 8);
        let disk = Track::from_samples(samples.clone(), rate, false);
        let resident = Track {
            samples: Arc::new(Samples::Memory(samples)),
            ..disk.clone()
        };
        for (speed, key) in [(100, 0), (25, 12), (200, -12)] {
            let mut players = [disk.clone(), resident.clone()].map(|track| {
                let (mut ctl, mut play) = pair(48000, 128);
                ctl.load(track).unwrap();
                ctl.update(Mix {
                    speed,
                    repeat: true,
                    ..Default::default()
                });
                ctl.transpose(key);
                // The loop wraps shortly after the fifth page boundary.
                ctl.region(1.02, 1.72);
                ctl.seek(1.69);
                play.before(&mut [[0.; 2]; 128]);
                ctl.play(true);
                (ctl, play)
            });
            let Some(crate::practice::Playback::File {
                stream: Some(stream),
                ..
            }) = players[0].1.track.as_deref_mut()
            else {
                panic!("stream expected")
            };
            // Preload the four pages for deterministic offline playback.
            let deadline = Instant::now() + Duration::from_secs(3);
            loop {
                stream.window(324480, 195840, 330240, true);
                if stream.slots.iter().all(|s| s.0 != EMPTY && s.1.is_some()) {
                    break;
                }
                assert!(Instant::now() < deadline);
                thread::sleep(Duration::from_millis(2));
            }
            for n in 0..160 {
                let [a, b] = players.each_mut().map(|(ctl, play)| {
                    if n == 100 {
                        ctl.region(0., 0.);
                    }
                    let mut block = [[0.; 2]; 128];
                    play.before(&mut block);
                    play.after(&mut block);
                    block
                });
                assert_eq!(a, b, "block {n}, speed {speed}, key {key}");
                assert_eq!(players[0].0.position(), players[1].0.position());
            }
        }
    }
}
