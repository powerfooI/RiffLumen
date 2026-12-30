//! Browsing is independent of the editable histories, transport and recorder.
//! Coalesce quick clicks into a single next job, never a queue of audio renders.
use super::*;
use rifflumen::{audio::listening::Player, preset::Preset, tone_match::ListeningSet, Diagnostic};
use std::thread::{self, JoinHandle};

#[derive(Clone, Copy)]
pub enum PreviewCommand {
    Play(usize),
    Inspect(usize),
    Step(bool),
    Toggle,
    Switch,
    Pin,
    Close,
}

pub struct Comparison {
    pub a: String,
    pub b: Preset,
    pub audio: ListeningSet,
    pub take: bool,
    pub waveforms: Vec<std::sync::Arc<[f32]>>,
}

#[derive(Default)]
pub struct Preview {
    pub entry: Option<Entry>,
    pub ready: Option<Comparison>,
    pub side_a: bool,
    pub pinned: Option<Preset>,
    player: Option<Player>,
    task: Option<JoinHandle<Result<Comparison>>>,
    queued: bool,
    autoplay: bool,
}

impl Preview {
    pub fn playing(&self) -> bool {
        self.player.is_some()
    }
    pub fn preparing(&self) -> bool {
        self.task.is_some()
    }
    pub fn position(&self) -> f32 {
        match (&self.player, &self.ready) {
            (Some(p), Some(c)) => p.position() as f32 / c.audio.frames() as f32,
            _ => 0.,
        }
    }
    pub(super) fn close(&mut self) {
        // An in-flight job still owns the single worker slot until polled.
        *self = Self {
            task: self.task.take(),
            ..Default::default()
        };
    }
    fn source(&self, audio: &ListeningSet) -> usize {
        if self.side_a {
            0
        } else {
            audio.count() - 1
        }
    }
}

impl Rig {
    pub fn preview_index(&self) -> Option<usize> {
        let current = self.preview.entry.as_ref()?;
        self.entries.iter().position(|e| e == current)
    }

    pub fn preview_allowed(&self) -> bool {
        self.browser.category == Category::Preset
            && self.packs.pending.is_none()
            && !self.loading()
            && self.audition.is_none()
            && !self.needs_recovery()
            && !self.session.transport().decoding()
            && self.hub.listening.is_none()
            && !matches!(self.page, Page::Tuner | Page::ToneMatch | Page::Live)
    }

    fn check_preview_output(&self) -> Result<()> {
        if self.session.has_audio_output() || self.recording() {
            return Err(self
                .text("Stop monitoring and playback first", "请先停止监听和回放")
                .into());
        }
        Ok(())
    }

    fn play_preview(&mut self) -> Result<()> {
        self.check_preview_output()?;
        let Some(c) = &self.preview.ready else {
            return Ok(());
        };
        let s = &self.session;
        let out = s.output();
        let device = s
            .outputs()
            .get(out.index)
            .filter(|_| !out.pending())
            .ok_or(Diagnostic::InvalidOutput)?;
        self.preview.player = Some(Player::open(
            device,
            out.channel * 2,
            s.format(),
            &c.audio,
            self.preview.source(&c.audio),
            s.master_db(),
            s.muted(),
        )?);
        Ok(())
    }

    fn render_preview(&mut self) -> Result<()> {
        let Some(entry) = self.preview.entry.clone() else {
            return Ok(());
        };
        let s = &self.session;
        let a = self
            .preview
            .pinned
            .as_ref()
            .unwrap_or_else(|| s.board())
            .clone();
        let locks = s.locks();
        let format = s.format();
        let dry = s
            .transport()
            .audio()
            .filter(|_| s.transport().reamp())
            .cloned();
        let worker = thread::Builder::new()
            .name("preset-preview".into())
            .spawn(move || {
                let b = match entry {
                    Entry::File(path) => library::load(&path)?,
                    Entry::Factory(n) => factory(n),
                };
                let audio = ListeningSet::presets(&a, &b, format, locks, dry.as_ref())?;
                let step = audio.frames().div_ceil(512);
                let waveforms = (0..audio.count())
                    .map(|side| {
                        (0..audio.frames())
                            .step_by(step)
                            .map(|start| {
                                (start..(start + step).min(audio.frames())).fold(0f32, |peak, i| {
                                    let [l, r] = audio.sample(side, i);
                                    peak.max(l.abs()).max(r.abs())
                                })
                            })
                            .collect()
                    })
                    .collect();
                Ok(Comparison {
                    a: a.name,
                    b,
                    audio,
                    take: dry.is_some(),
                    waveforms,
                })
            });
        match worker {
            Ok(task) => self.preview.task = Some(task),
            Err(e) => {
                self.preview.close();
                return Err(e.into());
            }
        }
        Ok(())
    }

    pub(super) fn poll_preview(&mut self) -> Result<bool> {
        if self.preview.entry.is_some()
            && (!self.preview_allowed()
                || self.session.has_audio_output()
                    && (self.preview.playing() || self.preview.autoplay))
        {
            self.preview.close();
            return Ok(true);
        }
        if let Some(player) = &self.preview.player {
            if let Err(e) = player.update(self.session.master_db(), self.session.muted()) {
                self.preview.player = None;
                return Err(e);
            }
            return Ok(true);
        }
        if !self
            .preview
            .task
            .as_ref()
            .is_some_and(JoinHandle::is_finished)
        {
            return Ok(false);
        }
        let done = self.preview.task.take().unwrap().join();
        if self.preview.entry.is_none() {
            return Ok(true);
        }
        if std::mem::take(&mut self.preview.queued) {
            self.render_preview()?;
            return Ok(true);
        }
        match done.unwrap_or_else(|_| Err("Preview worker stopped".into())) {
            Ok(c) => self.preview.ready = Some(c),
            Err(e) => {
                self.preview.close();
                return Err(e);
            }
        }
        if std::mem::take(&mut self.preview.autoplay) {
            self.play_preview()?;
        }
        Ok(true)
    }

    pub(super) fn preview_action(&mut self, cmd: PreviewCommand) -> Result<()> {
        use PreviewCommand::*;
        if !self.preview_allowed() && !matches!(cmd, Close) {
            return Ok(());
        }
        match cmd {
            Close => self.preview.close(),
            Play(i) | Inspect(i) => {
                let Some(entry) = self.entries.get(i).cloned() else {
                    return Ok(());
                };
                let play = matches!(cmd, Play(_));
                if play {
                    self.check_preview_output()?;
                }
                if self.preview.entry.as_ref() == Some(&entry) {
                    if play && self.preview.ready.is_some() {
                        return self.preview_action(Toggle);
                    }
                    if play {
                        self.preview.autoplay = !self.preview.autoplay;
                    }
                    return Ok(());
                }
                self.preview.entry = Some(entry);
                self.preview.ready = None;
                self.preview.side_a = false;
                self.preview.player = None;
                self.preview.autoplay = play;
                if self.preview.preparing() {
                    self.preview.queued = true;
                } else {
                    self.render_preview()?;
                }
            }
            Step(forward) => {
                let n = self.entries.len();
                if n > 0 {
                    let i = self
                        .preview_index()
                        .map_or(0, |i| (i + if forward { 1 } else { n - 1 }) % n);
                    if n > 1 || self.preview_index().is_none() {
                        return self.preview_action(Play(i));
                    }
                }
            }
            Toggle if self.preview.playing() => self.preview.player = None,
            Toggle => self.play_preview()?,
            Switch => {
                if let Some(c) = &self.preview.ready {
                    if c.audio.count() == 2 {
                        self.preview.side_a = !self.preview.side_a;
                        if let Some(p) = &self.preview.player {
                            p.select(self.preview.source(&c.audio));
                        }
                    }
                }
            }
            Pin => {
                if let Some(c) = &self.preview.ready {
                    self.preview.pinned = Some(c.b.clone());
                }
            }
        }
        Ok(())
    }
}
