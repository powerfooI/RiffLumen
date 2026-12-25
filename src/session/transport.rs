//! Frontend-independent practice controls. Decoding is asynchronous and
//! publishing a track is transactional, even when monitoring is stopped.
use super::Session;
use crate::{
    practice::{looper, Mix, Practice, Track},
    Diagnostic, Result,
};
use std::{
    path::{Path, PathBuf},
    thread::{self, JoinHandle},
    time::Instant,
};

mod import;
mod tap;

struct Source {
    path: PathBuf,
    reamp: bool,
    audio: Track,
}

#[derive(Default)]
pub struct Transport {
    pub(super) mix: Mix,
    pub(super) loop_options: looper::Options,
    pub(super) drums: u8,
    pub(super) semitones: i8,
    pub(super) cue: f32,
    pub(super) region_start: f32,
    pub(super) region_end: f32,
    pub(super) last_take: Option<PathBuf>,
    source: Option<Source>,
    decoder: Option<JoinHandle<Result<Source>>>,
    pub(super) last_click: u8,
    pub(super) taps: tap::Taps,
}

impl Transport {
    pub fn mix(&self) -> Mix {
        self.mix
    }
    pub fn loop_options(&self) -> looper::Options {
        self.loop_options
    }
    pub fn drums(&self) -> u8 {
        self.drums
    }
    pub fn semitones(&self) -> i8 {
        self.semitones
    }
    pub fn region(&self) -> (f32, f32) {
        (self.region_start, self.region_end)
    }
    pub fn last_take(&self) -> Option<&Path> {
        self.last_take.as_deref()
    }

    pub fn audio(&self) -> Option<&Track> {
        self.source.as_ref().map(|s| &s.audio)
    }
    pub fn path(&self) -> Option<&Path> {
        self.source.as_ref().map(|s| s.path.as_path())
    }
    pub fn reamp(&self) -> bool {
        self.source.as_ref().is_some_and(|s| s.reamp)
    }
    pub fn duration(&self) -> f32 {
        self.audio().map_or(0., Track::duration)
    }
    pub fn decoding(&self) -> bool {
        self.decoder.is_some()
    }
    pub(super) fn load(&mut self, path: PathBuf, reamp: bool) -> Result<()> {
        self.decode(move || {
            let audio = Track::load(&path, reamp)?;
            Ok(Source { path, reamp, audio })
        })
    }

    fn decode(&mut self, load: impl FnOnce() -> Result<Source> + Send + 'static) -> Result<()> {
        if self.decoding() {
            return Err(Diagnostic::DecoderBusy.into());
        }
        self.decoder = Some(
            thread::Builder::new()
                .name("track-decode".into())
                .spawn(load)?,
        );
        Ok(())
    }

    pub(super) fn tap(&mut self, now: Instant) {
        if let Some(bpm) = self.taps.press(now) {
            self.mix.bpm = bpm;
        }
    }

    pub(super) fn mount(&self, practice: &mut Practice) -> Result<()> {
        if let Some(track) = self.audio() {
            practice.load(track.clone())?;
            practice.seek(self.cue);
            practice.region(self.region_start, self.region_end);
        }
        self.sync(practice);
        Ok(())
    }

    pub(super) fn sync(&self, practice: &Practice) {
        practice.update(self.mix);
        practice.drums(self.drums);
        practice.looper.configure(self.loop_options);
        practice.transpose(self.semitones);
    }
}

impl Session {
    pub fn transport(&self) -> &Transport {
        &self.transport
    }
    pub fn load_track(&mut self, path: PathBuf, reamp: bool) -> Result<()> {
        self.transport.load(path, reamp)
    }

    /// Add a backing file to this library and cue it only after a successful import.
    pub fn import_backing(&mut self, path: PathBuf, home: &Path) -> Result<()> {
        let folder = home.join(crate::library::Category::Backing.folder());
        self.transport
            .decode(move || import::backing(path, &folder))
    }

    /// Returns true exactly when a decoded source becomes current.
    pub fn poll_track(&mut self) -> Result<bool> {
        let t = &mut self.transport;
        if !t.decoder.as_ref().is_some_and(JoinHandle::is_finished) {
            return Ok(false);
        }
        let next = t
            .decoder
            .take()
            .unwrap()
            .join()
            .map_err(|_| Diagnostic::DecoderStopped)??;
        if let Some(m) = &mut self.monitor {
            m.practice.load(next.audio.clone())?;
            m.practice.region(0., 0.);
            m.practice.play(true);
        }
        self.stop_preview();
        self.comparison.reset_source();
        let t = &mut self.transport;
        t.source = Some(next);
        t.cue = 0.;
        t.region_start = 0.;
        t.region_end = 0.;
        Ok(true)
    }

    /// Publish an already decoded project track, always paused. Never start
    /// the microphone or autoplay when recalling a workspace.
    pub fn cue_project(&mut self, path: PathBuf, audio: Track) -> Result<()> {
        if self.transport.decoding() {
            return Err(Diagnostic::DecoderBusy.into());
        }
        if let Some(m) = &mut self.monitor {
            m.practice.load(audio.clone())?;
        }
        self.stop_preview();
        self.comparison.reset_source();
        let t = &mut self.transport;
        t.source = Some(Source {
            path,
            audio,
            reamp: false,
        });
        t.cue = 0.;
        t.region_start = 0.;
        t.region_end = 0.;
        Ok(())
    }

    pub fn forget_take(&mut self, path: &Path) {
        if self.transport.last_take() == Some(path) {
            self.transport.last_take = None;
        }
    }

    /// Start a dry/wet take or finish the active one and return its duration.
    pub fn toggle_recording(&mut self, folder: &Path) -> Result<Option<f32>> {
        self.toggle_layered_recording(folder, false)
    }

    pub fn toggle_layered_recording(
        &mut self,
        folder: &Path,
        include: bool,
    ) -> Result<Option<f32>> {
        let m = self.monitor.as_mut().ok_or(Diagnostic::MonitorRequired)?;
        let recorder = &mut m.practice.recorder;
        if recorder.running() {
            Ok(Some(recorder.stop()? as f32 / self.format.rate as f32))
        } else {
            self.transport.last_take = Some(recorder.start_with_layers(folder, include)?.dry);
            Ok(None)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{preset::Preset, Format};
    use std::time::Duration;

    #[test]
    fn a_failed_decode_leaves_the_previous_track_and_loop_intact() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("test.wav");
        let mut wav = hound::WavWriter::create(
            &path,
            hound::WavSpec {
                channels: 1,
                sample_rate: 48000,
                bits_per_sample: 32,
                sample_format: hound::SampleFormat::Float,
            },
        )
        .unwrap();
        for _ in 0..480 {
            wav.write_sample(0.25f32).unwrap();
        }
        wav.finalize().unwrap();
        let mut s = Session::new(
            Preset::empty("Test"),
            Format {
                rate: 48000,
                size: 128,
            },
            0,
            vec![],
            vec![],
        );
        let wait = |s: &mut Session| -> Result<bool> {
            let start = Instant::now();
            while s.transport().decoding() {
                if s.poll_track()? {
                    return Ok(true);
                }
                assert!(start.elapsed() < Duration::from_secs(5));
                thread::sleep(Duration::from_millis(1));
            }
            Ok(false)
        };
        s.load_track(path.clone(), true).unwrap();
        assert!(s.load_track(path.clone(), false).is_err());
        assert!(wait(&mut s).unwrap());
        s.set_region(0., 0.005).unwrap();
        s.load_track(temp.path().join("missing.wav"), false)
            .unwrap();
        assert!(wait(&mut s).is_err());
        assert_eq!(s.transport().path(), Some(path.as_path()));
        assert!(s.transport().reamp());
        assert_eq!(s.transport().region(), (0., 0.005));
        assert!(!s.transport().decoding());
    }
}
