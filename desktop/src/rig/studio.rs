//! Control-thread state for the desktop studio. Large audio work is delegated
//! to the existing preparation worker and never runs inside the callback.
mod devices;
mod projects;
mod updates;
use super::*;
use devices::{Delay, Watch};
use projects::Project;
use rifflumen::practice::mixdown::{wet_path, Mixdown};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, fs, path::Path, process::Command as Process};

#[derive(Clone, Copy, PartialEq)]
pub enum Panel {
    Settings,
    Setup,
    Latency,
    Mixer,
    Projects,
}

#[derive(Clone, Copy)]
pub enum Command {
    Show(Panel),
    Scan,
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
    Preview,
    Level(usize, i16),
    Mute(usize),
    Solo(usize),
    Offset(i16),
    Reset,
    Star,
    Trash,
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
    pub offset: f32,
    pub project: Option<String>,
}
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Preferences {
    pub compact: bool,
    pub layers: bool,
    delay: Option<Delay>,
    takes: BTreeMap<String, Take>,
    pub projects: Vec<Project>,
}

#[derive(Default)]
pub struct Hub {
    pub prefs: Preferences,
    protected: bool,
    pub selected: Option<PathBuf>,
    pub mix: Mixdown,
    pub layered: bool,
    pub compare: [Option<PathBuf>; 2],
    pub project: Option<usize>,
    pub confirm: bool,
    pub probing: bool,
    pub armed: bool,
    pub loop_connected: bool,
    pub update: String,
    pub download: Option<String>,
    pub exported: Option<PathBuf>,
    pub preview: Option<tempfile::TempDir>,
    pub listening: Option<(usize, f32)>,
    watch: Watch,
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
    fn writable_studio(&self) -> Result<()> {
        if self.hub.protected
            || !matches!(
                self.store.as_ref().map(Store::access),
                Some(Access::Writable)
            )
        {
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
        Ok(())
    }
    pub(super) fn register_take(&mut self) -> Result<()> {
        let Some(path) = self.session.transport().last_take() else {
            return Ok(());
        };
        let k = key(path)?;
        let offset = self.delay().unwrap_or(0.);
        let project = self.hub.project_name().map(str::to_owned);
        if project.is_some() || offset != 0. {
            if let Err(e) = self.save_studio(|prefs| {
                prefs.takes.insert(
                    k,
                    Take {
                        project,
                        offset,
                        ..Default::default()
                    },
                );
            }) {
                self.message = format!(
                    "{}  /  {e}",
                    self.text("Recording without metadata", "正在录音，未能保存关联信息")
                );
            }
        }
        Ok(())
    }
    pub fn select_take(&mut self, path: PathBuf) -> Result<()> {
        if self.recording()
            || self.loading()
            || path.parent() != Some(self.home.join("takes").as_path())
            || !path.is_file()
            || !wet_path(&path)?.is_file()
        {
            return Err("Select a completed recording pair".into());
        }
        self.hub.mix = Mixdown {
            offset_ms: self.hub.take(&path).map_or(0., |t| t.offset),
            ..Default::default()
        };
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
        let id = key(&path)?;
        retire(&self.home, &path)?;
        for slot in &mut self.hub.compare {
            if slot.as_ref() == Some(&path) {
                *slot = None;
            }
        }
        self.session.forget_take(&path);
        self.hub.selected = None;
        self.set_page(Page::Practice);
        self.save_studio(|prefs| {
            prefs.takes.remove(&id);
        })?;
        self.message = self
            .text(
                "Moved to Removed in the library",
                "已移到资料库 Removed 目录",
            )
            .into();
        Ok(())
    }
    fn mix_take(&mut self, stems: bool, preview: bool) -> Result<()> {
        let path = self.hub.selected.clone().ok_or("No take selected")?;
        let mix = self.hub.mix.clone();
        let folder = if preview {
            std::env::temp_dir()
        } else {
            self.home.join("Exports")
        };
        self.prepare(
            move |_| {
                let folder = mix.render(&path, &folder, stems)?;
                let audio = if preview {
                    Some(rifflumen::practice::Track::load(
                        &folder.path().join("Mix.wav"),
                        false,
                    )?)
                } else {
                    None
                };
                Ok((folder, audio))
            },
            move |rig, (folder, audio)| {
                if let Some(track) = audio {
                    rig.play_sample(track, 2, 0.)?;
                    rig.hub.preview = Some(folder);
                } else {
                    rig.hub.exported = Some(folder.keep());
                    rig.message = rig.text("Export complete", "导出完成").into();
                }
                Ok(())
            },
        )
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
            self.hub.preview = None;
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
        match cmd {
            Show(panel) => self.set_page(Page::Hub(panel)),
            Scan => self.scan_devices()?,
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
                if let Some(path) = self.hub.selected.clone() {
                    self.select_take(path)?;
                }
            }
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
        Ok(())
    }
}

// Move the complete set outside the browser. A failed move rolls back the
// earlier files. Never let TempDir remove recordings during error unwinding.
fn retire(home: &Path, path: &Path) -> Result<()> {
    let root = home.join("takes");
    if path.parent() != Some(&root) || root.symlink_metadata()?.is_symlink() {
        return Err("Invalid take directory".into());
    }
    let mut files = vec![path.to_owned(), wet_path(path)?];
    let aux = path.with_extension("rlback");
    if aux.try_exists()? {
        files.push(aux);
    }
    for file in &files {
        if !file.symlink_metadata()?.is_file() {
            return Err("Not a regular take".into());
        }
    }
    let removed = home.join("Removed");
    fs::create_dir_all(&removed)?;
    if removed.symlink_metadata()?.is_symlink() {
        return Err("Invalid destination".into());
    }
    let folder = tempfile::Builder::new()
        .prefix("Take-")
        .tempdir_in(removed)?
        .keep();
    for (i, from) in files.iter().enumerate() {
        if let Err(e) = fs::rename(from, folder.join(from.file_name().unwrap())) {
            for old in files[..i].iter().rev() {
                fs::rename(folder.join(old.file_name().unwrap()), old)?;
            }
            return Err(e.into());
        }
    }
    Ok(())
}
