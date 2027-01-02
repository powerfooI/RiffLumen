//! Control-thread state for the desktop studio. Large audio work is delegated
//! to the existing preparation worker and never runs inside the callback.
mod archive;
mod devices;
mod passages;
mod projects;
mod sound;
mod versions;
pub use sound::Sound;
mod updates;
use super::*;
use devices::{Delay, Watch};
pub(crate) use projects::Project;
use rifflumen::practice::mixdown::{wet_path, Faders, LiveMix, Mixdown};
use serde::{Deserialize, Serialize};
use std::sync::{
    atomic::{AtomicU8, Ordering},
    Arc,
};
use std::{collections::BTreeMap, fs, path::Path, process::Command as Process};

#[derive(Clone, Copy, PartialEq)]
pub enum Panel {
    Settings,
    Setup,
    Latency,
    Mixer,
    Versions,
    Projects,
    Recovery,
}

impl Panel {
    pub fn is_practice(self) -> bool {
        matches!(
            self,
            Self::Projects | Self::Recovery | Self::Mixer | Self::Versions
        )
    }
}

#[derive(Clone, Copy)]
pub enum Command {
    Show(Panel),
    Scan,
    TestOutput,
    Arm,
    Probe,
    Unplugged,
    ClearDelay,
    Layers,
    Compact,
    Check,
    Download,
    Reveal(bool),
    Export(bool),
    Reamp,
    Version(usize),
    RestoreTone,
    Resume,
    LastTake,
    ForgetPractice,
    Passage(usize, bool),
    Ladder,
    Preview,
    Level(usize, i16),
    Mute(usize),
    Solo(usize),
    Offset(i16),
    Reset,
    Star,
    Trash,
    Restore(usize),
    Repair(usize),
    Assign(usize),
    Compare(usize),
    Recall(usize),
    Update,
    Detach,
    Related(usize),
}

#[derive(Default, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Take {
    pub name: String,
    pub star: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tone: Option<Box<versions::Tone>>,
    pub note: String,
    root: Option<String>,
    pub backing: Option<PathBuf>,
    pub offset: f32,
    performance_frames: Option<u32>,
    pub mix: Option<Mixdown>,
    pub project: Option<String>,
}
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Preferences {
    pub compact: bool,
    pub layers: bool,
    delay: Option<Delay>,
    takes: BTreeMap<String, Take>,
    #[serde(default)]
    removed: BTreeMap<String, Take>,
    pub projects: Vec<Project>,
    pub resume: Option<Project>,
    passages: BTreeMap<PathBuf, [Option<passages::Passage>; 3]>,
}

#[derive(Default)]
pub struct Hub {
    pub prefs: Preferences,
    pub ladder: Option<u32>,
    resume_at: Option<Instant>,
    pub(super) render_progress: Option<Arc<AtomicU8>>,
    pub rendered: u8,
    protected: bool,
    pub selected: Option<PathBuf>,
    pub(super) mixer_from_projects: bool,
    pub mix: Mixdown,
    pub layered: bool,
    pub compare: [Option<PathBuf>; 2],
    pub project: Option<usize>,
    pub interrupted: Vec<PathBuf>,
    pub removed: Vec<PathBuf>,
    pub confirm: bool,
    pub probing: bool,
    pub armed: bool,
    pub loop_connected: bool,
    pub update: String,
    pub download: Option<String>,
    pub exported: Option<PathBuf>,
    faders: Option<Faders>,
    pub(super) save_at: Option<Instant>,
    pub listening: Option<(usize, f32)>,
    watch: Watch,
    signals: sound::Signals,
    last_signal: Option<Sound>,
}
fn key(path: &Path) -> Result<String> {
    Ok(path
        .file_name()
        .and_then(|v| v.to_str())
        .filter(|v| v.ends_with("-dry.wav"))
        .ok_or("Invalid take")?
        .to_owned())
}
fn name(text: &str) -> Result<String> {
    let value = text.trim();
    if value.is_empty() || value.chars().count() > 64 || value.chars().any(char::is_control) {
        return Err("Use 1–64 printable characters".into());
    }
    Ok(value.to_owned())
}

impl Hub {
    pub(super) fn read(home: &Path) -> Self {
        let path = home.join("studio-v1.json");
        let load = || -> Result<Preferences> {
            if !path.try_exists()? {
                return Ok(Preferences::default());
            }
            if path.metadata()?.len() > 8_388_608 {
                return Err("Studio data too large".into());
            }
            Ok(serde_json::from_slice(&fs::read(path)?)?)
        };
        match load() {
            Ok(prefs) => Self {
                prefs,
                ..Default::default()
            },
            Err(_) => Self {
                protected: true,
                ..Default::default()
            },
        }
    }
    pub fn take(&self, path: &Path) -> Option<&Take> {
        self.prefs.takes.get(path.file_name()?.to_str()?)
    }
    pub fn title(&self, path: &Path) -> String {
        self.take(path)
            .map(|t| t.name.clone())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| {
                path.file_stem()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .trim_end_matches("-dry")
                    .to_owned()
            })
    }
    pub fn project_name(&self) -> Option<&str> {
        self.prefs
            .projects
            .get(self.project?)
            .map(|p| p.name.as_str())
    }
    fn selected_key(&self) -> Result<String> {
        key(self.selected.as_deref().ok_or("No take selected")?)
    }
}

impl Rig {
    // Studio metadata is keyed by the dry filename in the top-level takes folder.
    // An orphaned wet file still belongs to that take, a nested copy does not.
    pub fn recording_info(&self, path: &Path) -> Option<&Take> {
        if path.parent()? != self.home.join("takes") {
            return None;
        }
        if let Some(stem) = path.file_name()?.to_str()?.strip_suffix("-wet.wav") {
            self.hub
                .take(&path.with_file_name(format!("{stem}-dry.wav")))
        } else {
            self.hub.take(path)
        }
    }

    pub fn studio_writable(&self) -> bool {
        !self.hub.protected
            && matches!(
                self.store.as_ref().map(Store::access),
                Some(Access::Writable)
            )
    }
    fn writable_studio(&self) -> Result<()> {
        if !self.studio_writable() {
            return Err(self
                .text(
                    "Studio data is read-only. Check the library.",
                    "工作室设置只读，请检查资料库。",
                )
                .into());
        }
        Ok(())
    }
    fn save_studio(&mut self, change: impl FnOnce(&mut Preferences)) -> Result<()> {
        self.writable_studio()?;
        let mut prefs = self.hub.prefs.clone();
        change(&mut prefs);
        let data = serde_json::to_vec(&prefs)?;
        if data.len() > 8_388_608 {
            return Err("Studio data too large".into());
        }
        library::atomic_write(&self.home.join("studio-v1.json"), &data, true)?;
        self.hub.prefs = prefs;
        self.hub.save_at = None;
        Ok(())
    }
    pub(super) fn register_take(&mut self) -> Result<()> {
        let Some(path) = self.session.transport().last_take() else {
            return Ok(());
        };
        let k = key(path)?;
        let offset = self.delay().unwrap_or(0.);
        let project = self.hub.project_name().map(str::to_owned);
        let backing = self.backing().map(Path::to_owned);
        let tone = self.capture_tone();
        if let Err(e) = self.save_studio(|prefs| {
            prefs.takes.insert(
                k,
                Take {
                    project,
                    backing,
                    tone: Some(tone),
                    offset,
                    ..Default::default()
                },
            );
        }) {
            self.message = format!(
                "{}\n{e}",
                self.text("Recording without metadata", "正在录音，未能保存关联信息")
            );
        }
        Ok(())
    }
    pub fn select_take(&mut self, path: PathBuf) -> Result<()> {
        if self.recording()
            || self.loading()
            || path.parent() != Some(self.home.join("takes").as_path())
            || path.with_extension("recording").try_exists()?
            || !path.is_file()
            || !wet_path(&path)?.is_file()
        {
            return Err("Select a completed recording pair".into());
        }
        self.stop_sample()?;
        self.flush_mix(true)?;
        let meta = self.hub.take(&path);
        self.hub.mix = meta.and_then(|t| t.mix.clone()).unwrap_or_else(|| Mixdown {
            offset_ms: meta.map_or(0., |t| t.offset),
            ..Default::default()
        });
        self.hub.layered = path.with_extension("rlback").is_file();
        self.hub.selected = Some(path);
        self.hub.confirm = false;
        self.hub.exported = None;
        self.set_page(Page::Hub(Panel::Mixer));
        Ok(())
    }
    pub fn rename_take(&mut self, text: &str) -> Result<()> {
        let k = self.hub.selected_key()?;
        let value = name(text)?;
        self.save_studio(|prefs| prefs.takes.entry(k).or_default().name = value)
    }
    fn trash(&mut self) -> Result<()> {
        if !self.hub.confirm {
            self.hub.confirm = true;
            return Ok(());
        }
        self.writable_studio()?;
        let path = self.hub.selected.clone().ok_or("No take selected")?;
        let wet = wet_path(&path)?;
        if self.recording()
            || self.session.transport().decoding()
            || self
                .session
                .transport()
                .path()
                .is_some_and(|p| p == path || p == wet)
        {
            return Err(self
                .text(
                    "Unload this take by choosing another track first.",
                    "请先载入另一条音轨，再移除这条录音。",
                )
                .into());
        }
        self.archive(&path)?;
        for slot in &mut self.hub.compare {
            if slot.as_ref() == Some(&path) {
                *slot = None;
            }
        }
        self.session.forget_take(&path);
        self.hub.selected = None;
        self.set_page(self.back_page());
        self.message = self
            .text("Recording moved to Trash", "录音已移到回收站")
            .into();
        Ok(())
    }
    pub fn rendering(&self) -> bool {
        self.hub.render_progress.is_some()
    }
    pub(super) fn poll_render(&mut self) -> bool {
        let Some(progress) = &self.hub.render_progress else {
            return false;
        };
        let pct = progress.load(Ordering::Relaxed);
        std::mem::replace(&mut self.hub.rendered, pct) != pct
    }
    fn render_version(&mut self) -> Result<()> {
        self.writable_studio()?;
        if self.page != Page::Hub(Panel::Mixer)
            || self.recording()
            || self.session.transport().decoding()
        {
            return Err(self
                .text("Select a finished take first", "请先选中一条已完成的录音")
                .into());
        }
        self.stop_sample()?;
        self.flush_mix(true)?;
        let source = self.hub.selected.clone().ok_or("No take selected")?;
        let path = source.clone();
        let board = self.session.board().clone();
        let locks = self.session.locks();
        let mut meta = self.hub.take(&source).cloned().unwrap_or_default();
        let source_id = key(&source)?;
        let root = meta.root.get_or_insert(source_id.clone()).clone();
        let root_path = source.with_file_name(&root);
        meta.note.clear();
        meta.tone = Some(self.capture_tone());
        meta.name = format!(
            "{} ({})",
            self.hub
                .title(&root_path)
                .chars()
                .take(30)
                .collect::<String>(),
            board.name.chars().take(31).collect::<String>()
        );
        meta.star = false;
        let frames = meta.performance_frames;
        let mut mix = self.hub.mix.clone();
        mix.mute[0] = true;
        mix.mute[1] = false;
        mix.solo.fill(false);
        meta.mix = Some(mix);
        let progress = Arc::new(AtomicU8::new(0));
        let worker = Arc::downgrade(&progress);
        self.prepare(
            move |format| {
                rifflumen::practice::mixdown::reamp(
                    &path,
                    frames,
                    &board,
                    locks,
                    format.size,
                    |pct| {
                        worker.upgrade().is_some_and(|p| {
                            p.store(pct, Ordering::Relaxed);
                            true
                        })
                    },
                )
            },
            move |r, version| {
                if r.page != Page::Hub(Panel::Mixer)
                    || r.hub.selected.as_ref() != Some(&source)
                    || r.recording()
                {
                    return Ok(());
                }
                let folder = r.home.join("takes");
                let id = key(&version.dry)?;
                let dest = folder.join(&id);
                if r.hub.prefs.takes.contains_key(&id) {
                    return Err("Take name already exists".into());
                }
                meta.performance_frames = Some(version.performance_frames);
                archive::transfer(&version.dry, &folder, || {
                    r.save_studio(|prefs| {
                        prefs.takes.entry(source_id).or_default();
                        prefs.takes.insert(id, meta);
                    })
                })?;
                r.select_take(dest.clone())?;
                r.hub.compare = [Some(source), Some(dest)];
                r.message = if version.peak > 1. {
                    r.text(
                        "New wet take exceeds 0 dBFS. Lower Wet before mixing.",
                        "新湿声超过 0 dBFS，请调低湿声推子。",
                    )
                } else {
                    r.text(
                        "A is the original. B is your new wet take.",
                        "A 为原录音，B 为新音色版本。",
                    )
                }
                .into();
                Ok(())
            },
        )?;
        self.hub.rendered = 0;
        self.hub.render_progress = Some(progress);
        Ok(())
    }

    fn mix_take(&mut self, stems: bool, preview: bool) -> Result<()> {
        let path = self.hub.selected.clone().ok_or("No take selected")?;
        let mix = self.hub.mix.clone();
        if preview {
            return self.prepare(
                move |_| LiveMix::prepare(&path, &mix),
                |r, (stream, faders)| {
                    if r.page == Page::Hub(Panel::Mixer) {
                        let cue = r.session.playback_position();
                        // Faders can move while the first audio page is prepared.
                        faders.update(&r.hub.mix);
                        r.session.listen_mix(stream)?;
                        r.hub.faders = Some(faders);
                        r.hub.listening = Some((2, cue));
                    }
                    Ok(())
                },
            );
        }
        let exports = self.home.join("Exports");
        self.prepare(
            move |_| mix.render(&path, &exports, stems),
            |rig, folder| {
                rig.hub.exported = Some(folder.keep());
                rig.message = rig.text("Export complete", "导出完成").into();
                Ok(())
            },
        )
    }
    pub(super) fn flush_mix(&mut self, force: bool) -> Result<()> {
        if self
            .hub
            .save_at
            .is_some_and(|t| force || Instant::now() >= t)
        {
            self.hub.save_at = None;
            self.save_studio(|_| {})?;
        }
        Ok(())
    }
    fn play_sample(
        &mut self,
        track: rifflumen::practice::Track,
        slot: usize,
        start: f32,
    ) -> Result<()> {
        if self.page != Page::Hub(Panel::Mixer) {
            return Ok(());
        }
        let cue = self.session.playback_position();
        self.session.listen_take(track, start)?;
        self.hub.listening = Some((slot, cue));
        Ok(())
    }
    pub(super) fn stop_sample(&mut self) -> Result<()> {
        if let Some((_, cue)) = self.hub.listening.take() {
            self.session.finish_take(cue)?;
            self.hub.faders = None;
        }
        Ok(())
    }
    pub(super) fn hub_command(&mut self, cmd: Command) -> Result<()> {
        use Command::*;
        if !matches!(cmd, Trash) {
            self.hub.confirm = false;
        }
        if !matches!(cmd, Probe) {
            self.hub.armed = false;
        }
        let mixing = matches!(cmd, Level(..) | Mute(_) | Solo(_) | Offset(_) | Reset);
        if mixing && self.page != Page::Hub(Panel::Mixer) {
            return Ok(());
        }
        match cmd {
            Show(Panel::Recovery) => self.open_recovery()?,
            Repair(i) => self.repair(i)?,
            Restore(i) => self.restore_take(i)?,
            Show(panel) => self.set_page(Page::Hub(panel)),
            Scan => self.scan_devices()?,
            TestOutput => self.check_output()?,
            Arm => {
                self.hub.armed = true;
                self.hub.loop_connected = true;
            }
            Unplugged => self.hub.loop_connected = false,
            Probe => self.measure_delay()?,
            ClearDelay => self.save_studio(|p| p.delay = None)?,
            Layers if !self.recording() => self.save_studio(|p| p.layers = !p.layers)?,
            Layers => (),
            Compact => self.save_studio(|p| p.compact = !p.compact)?,
            Check => self.check_updates()?,
            Download => {
                if let Some(url) = &self.hub.download {
                    Process::new("/usr/bin/open").arg(url).spawn()?;
                }
            }
            Reveal(exports) => {
                let path = if exports {
                    self.hub
                        .exported
                        .clone()
                        .unwrap_or_else(|| self.home.join("Exports"))
                } else {
                    self.home.clone()
                };
                fs::create_dir_all(&path)?;
                Process::new("/usr/bin/open").arg(path).spawn()?;
            }
            Level(i, value) => {
                if let Some(v) = self.hub.mix.levels.get_mut(i) {
                    *v = value.clamp(0, 200) as u16;
                }
            }
            Mute(i) => {
                if let Some(v) = self.hub.mix.mute.get_mut(i) {
                    *v = !*v;
                    if *v {
                        self.hub.mix.solo[i] = false;
                    }
                }
            }
            Solo(i) => {
                if let Some(v) = self.hub.mix.solo.get_mut(i) {
                    *v = !*v;
                    if *v {
                        self.hub.mix.mute[i] = false;
                    }
                }
            }
            Offset(step) => {
                self.hub.mix.offset_ms = (self.hub.mix.offset_ms + step as f32).clamp(-500., 500.)
            }
            Reset => {
                let offset_ms = self
                    .hub
                    .selected
                    .as_deref()
                    .and_then(|p| self.hub.take(p))
                    .map_or(0., |t| t.offset);
                self.hub.mix = Mixdown {
                    offset_ms,
                    ..Default::default()
                };
            }
            Reamp => self.render_version()?,
            Version(i) => self.open_version(i)?,
            RestoreTone => self.restore_tone()?,
            Resume => self.resume_practice()?,
            ForgetPractice => self.save_studio(|p| p.resume = None)?,
            LastTake => {
                let id = self
                    .hub
                    .resume_takes()
                    .next()
                    .cloned()
                    .ok_or("No previous take")?;
                self.select_take(self.home.join("takes").join(id))?;
            }
            Passage(i, remove) => self.passage(i, remove)?,
            Ladder => self.toggle_ladder()?,
            Export(stems) => self.mix_take(stems, false)?,
            Preview => {
                if self.hub.listening.is_some() {
                    self.stop_sample()?;
                } else {
                    self.mix_take(false, true)?;
                }
            }
            Star => {
                let k = self.hub.selected_key()?;
                self.save_studio(|p| {
                    let take = p.takes.entry(k).or_default();
                    take.star = !take.star;
                })?;
            }
            Trash => self.trash()?,
            Assign(i) => {
                if let Some(slot) = self.hub.compare.get_mut(i) {
                    *slot = self.hub.selected.clone();
                }
            }
            Compare(i) => {
                let prior = self.hub.listening.map(|(slot, _)| slot);
                let position = if matches!(prior, Some(0 | 1)) {
                    self.session.playback_position()
                } else {
                    0.
                };
                self.stop_sample()?;
                if prior != Some(i) {
                    if let Some(path) = self.hub.compare.get(i).and_then(Option::as_ref) {
                        let path = wet_path(path)?;
                        self.prepare(
                            move |_| rifflumen::practice::Track::load(&path, false),
                            move |r, track| r.play_sample(track, i, position),
                        )?;
                    }
                }
            }
            Recall(i) => self.recall_project(i)?,
            Update => self.update_project()?,
            Detach => self.hub.project = None,
            Related(i) => {
                let file = self.hub.related().nth(i).cloned();
                if let Some(file) = file {
                    self.select_take(self.home.join("takes").join(file))?;
                }
            }
        }
        if mixing {
            if let Some(faders) = &self.hub.faders {
                faders.update(&self.hub.mix);
            }
            let id = self.hub.selected_key()?;
            self.hub.prefs.takes.entry(id).or_default().mix = Some(self.hub.mix.clone());
            if self.studio_writable() {
                self.hub.save_at = Some(Instant::now() + std::time::Duration::from_millis(350));
            }
        }
        Ok(())
    }
}
