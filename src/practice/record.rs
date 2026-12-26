//! The callback sends synchronized dry and wet frames to a bounded queue.
//! The writer owns both WAV handles. Stopping drains the final block and
//! explicitly finalizes both headers, including on device shutdown.
pub mod recovery;
pub(super) mod space;
use crate::{wav::float_spec, Frame, Result};
use rtrb::{Consumer, Producer, RingBuffer};
use std::{
    fs::{self, File},
    io::BufWriter,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, AtomicUsize, Ordering::SeqCst},
        Arc,
    },
    thread::{self, JoinHandle},
    time::Duration,
};

#[derive(Clone, Copy, Default)]
struct Sample {
    dry: f32,
    wet: Frame,
    backing: Frame,
    rhythm: f32,
}
#[derive(Default)]
struct State {
    active: AtomicBool,
    writing: AtomicBool,
    lost: AtomicUsize,
}

pub(super) struct Capture {
    state: Arc<State>,
    tx: Producer<Sample>,
}
type Queue = Consumer<Sample>;
pub struct Recorder {
    state: Arc<State>,
    rx: Option<Queue>,
    thread: Option<JoinHandle<(Queue, Result<usize>)>>,
    rate: u32,
}
#[derive(Debug, Clone)]
pub struct Take {
    pub dry: PathBuf,
    pub wet: PathBuf,
}

pub(super) fn pair(rate: u32) -> (Recorder, Capture) {
    let (tx, rx) = RingBuffer::new(rate as usize * 2);
    let state = Arc::new(State::default());
    (
        Recorder {
            state: state.clone(),
            rx: Some(rx),
            thread: None,
            rate,
        },
        Capture { state, tx },
    )
}
impl Capture {
    pub fn send(&mut self, dry: &[Frame], wet: &[Frame], backing: &[Frame], rhythm: &[Frame]) {
        if !self.state.active.load(SeqCst) {
            return;
        }
        self.state.writing.store(true, SeqCst);
        if self.state.active.load(SeqCst) {
            if let Ok(mut block) = self.tx.write_chunk(dry.len()) {
                let (first, second) = block.as_mut_slices();
                for (i, sample) in first.iter_mut().chain(second).enumerate() {
                    *sample = Sample {
                        dry: dry[i][0],
                        wet: wet[i],
                        backing: backing[i],
                        rhythm: rhythm[i][0],
                    };
                }
                block.commit_all();
            } else {
                self.state.lost.fetch_add(dry.len(), SeqCst);
            }
        }
        self.state.writing.store(false, SeqCst);
    }
}

type Writer = hound::WavWriter<BufWriter<File>>;
pub(super) fn writer(path: &Path, rate: u32, channels: u16) -> Result<Writer> {
    Ok(hound::WavWriter::new(
        BufWriter::new(File::create_new(path)?),
        float_spec(rate, channels),
    )?)
}
fn drain(
    queue: &mut Queue,
    state: &State,
    mut dry: Writer,
    mut wet: Writer,
    mut layers: Option<Writer>,
    mut check: impl FnMut(usize) -> Result<()>,
) -> Result<(usize, Result<()>)> {
    let mut count = 0;
    // Checkpoint on the disk writer only. Bounded header staleness also
    // keeps long takes playable if the process is killed before finalization.
    let period = (dry.spec().sample_rate / 2).max(1) as usize;
    let mut checkpoint = period;
    let status = 'write: loop {
        while let Ok(s) = queue.pop() {
            dry.write_sample(s.dry)?;
            wet.write_sample(s.wet[0])?;
            wet.write_sample(s.wet[1])?;
            if let Some(w) = &mut layers {
                for x in [s.backing[0], s.backing[1], s.rhythm] {
                    w.write_sample(x)?;
                }
            }
            count += 1;
            if count == checkpoint {
                dry.flush()?;
                wet.flush()?;
                if let Some(w) = &mut layers {
                    w.flush()?;
                }
                if let Err(limit) = check(count) {
                    break 'write Err(limit);
                }
                checkpoint += period;
            }
        }
        if !state.active.load(SeqCst) && !state.writing.load(SeqCst) && queue.is_empty() {
            break Ok(());
        }
        thread::sleep(Duration::from_millis(5));
    };
    dry.finalize()?;
    wet.finalize()?;
    if let Some(w) = layers {
        w.finalize()?;
    }
    Ok((count, status))
}
impl Recorder {
    pub fn running(&self) -> bool {
        self.thread.is_some()
    }
    pub fn failed(&self) -> bool {
        self.thread.as_ref().is_some_and(JoinHandle::is_finished)
    }
    pub fn start(&mut self, folder: &Path) -> Result<Take> {
        self.start_with_layers(folder, false)
    }
    /// Optional guide tracks share the recording clock, including seeks and speed changes.
    pub fn start_with_layers(&mut self, folder: &Path, include: bool) -> Result<Take> {
        let (dir, rate) = (folder.to_owned(), self.rate);
        self.start_checked(folder, include, move |frames| {
            space::check(&dir, rate, include, frames)
        })
    }
    fn start_checked(
        &mut self,
        folder: &Path,
        include: bool,
        mut check: impl FnMut(usize) -> Result<()> + Send + 'static,
    ) -> Result<Take> {
        if self.running() {
            return Err("Already recording".into());
        }
        fs::create_dir_all(folder)?;
        check(0)?;
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)?
            .as_millis();
        let take = Take {
            dry: folder.join(format!("{stamp}-dry.wav")),
            wet: folder.join(format!("{stamp}-wet.wav")),
        };
        let dry = writer(&take.dry, self.rate, 1)?;
        let wet = match writer(&take.wet, self.rate, 2) {
            Ok(writer) => writer,
            Err(e) => {
                drop(dry);
                let _ = fs::remove_file(&take.dry);
                return Err(e);
            }
        };
        // Keep auxiliary audio out of both the WAV browser and the dry/wet pair.
        let layers = if include {
            match writer(&take.dry.with_extension("rlback"), self.rate, 3) {
                Ok(w) => Some(w),
                Err(e) => {
                    drop((dry, wet));
                    let _ = fs::remove_file(&take.dry);
                    let _ = fs::remove_file(&take.wet);
                    return Err(e);
                }
            }
        } else {
            None
        };
        let journal = match recovery::Journal::begin(&take, self.rate, include) {
            Ok(journal) => journal,
            Err(e) => {
                drop((dry, wet, layers));
                let _ = fs::remove_file(&take.dry);
                let _ = fs::remove_file(&take.wet);
                if include {
                    let _ = fs::remove_file(take.dry.with_extension("rlback"));
                }
                return Err(e);
            }
        };
        let mut rx = self.rx.take().ok_or("Recorder unavailable")?;
        while rx.pop().is_ok() {}
        let state = self.state.clone();
        state.lost.store(0, SeqCst);
        state.active.store(true, SeqCst);
        self.thread = Some(thread::spawn(move || {
            let result =
                drain(&mut rx, &state, dry, wet, layers, check).and_then(|(count, status)| {
                    // A controlled stop produced complete WAVs. A write or finalize
                    // error skips this path so recovery can still find the journal.
                    journal.finish()?;
                    status.map(|_| count)
                });
            state.active.store(false, SeqCst);
            (rx, result)
        }));
        Ok(take)
    }
    pub fn stop(&mut self) -> Result<usize> {
        self.state.active.store(false, SeqCst);
        let Some(handle) = self.thread.take() else {
            return Ok(0);
        };
        let (rx, result) = handle.join().map_err(|_| "Recording thread failed")?;
        self.rx = Some(rx);
        let frames = result?;
        let lost = self.state.lost.load(SeqCst);
        if lost != 0 {
            return Err(format!("Disk too slow: {lost} frames dropped").into());
        }
        Ok(frames)
    }
}
impl Drop for Recorder {
    fn drop(&mut self) {
        let _ = self.stop();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn low_space_preflight_creates_nothing_and_late_stop_leaves_a_playable_pair() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let (mut recorder, mut capture) = pair(8000);
        assert!(recorder
            .start_checked(dir.path(), true, |_| Err("full".into()))
            .is_err());
        assert_eq!(fs::read_dir(dir.path())?.count(), 0);
        let take = recorder.start_checked(dir.path(), true, |n| {
            if n == 0 {
                Ok(())
            } else {
                Err("full".into())
            }
        })?;
        let signal = vec![[0.25; 2]; 4096];
        capture.send(&signal, &signal, &signal, &signal);
        assert_eq!(recorder.stop().unwrap_err().to_string(), "full");
        assert!(!recovery::pending(&take.dry));
        for path in [take.dry.with_extension("rlback"), take.dry, take.wet] {
            assert_eq!(hound::WavReader::open(path)?.duration(), 4000);
        }
        Ok(())
    }

    #[test]
    fn overflow_reports_dropped_frames_and_finalizes_both_files() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let (mut recorder, mut capture) = pair(8000);
        let take = recorder.start(tmp.path())?;
        let oversized = vec![[0.; 2]; 16001];
        capture.send(&oversized, &oversized, &oversized, &oversized);
        capture.send(
            &[[0.1; 2]; 64],
            &[[0.2; 2]; 64],
            &[[0.; 2]; 64],
            &[[0.; 2]; 64],
        );
        let error = recorder.stop().unwrap_err().to_string();
        assert!(error.contains("16001 frames dropped"));
        assert!(!recorder.running());
        for path in [take.dry, take.wet] {
            assert_eq!(hound::WavReader::open(path)?.duration(), 64);
        }
        Ok(())
    }
}
