use super::*;
use rifflumen::{
    practice::Track,
    preset::Preset,
    session::{PracticeControl as Control, PreparedTone},
};

#[derive(Clone, Serialize, Deserialize)]
pub struct Project {
    pub name: String,
    pub track: PathBuf,
    pub board: Preset,
    pub speed: u8,
    pub tempo: u16,
    pub pitch: i8,
    beats: u8,
    backing: u8,
    click: u8,
    pub region: (f32, f32),
    repeat: bool,
    cue: f32,
}

impl Hub {
    pub fn related(&self) -> impl Iterator<Item = &String> {
        let project = self.project_name();
        self.prefs.takes.iter().rev().filter_map(move |(id, t)| {
            (project.is_some()
                && t.project.as_deref() == project
                && Path::new(id).file_name() == Some(id.as_ref()))
            .then_some(id)
        })
    }
}
impl Rig {
    fn project_snapshot(&self, name: String) -> Result<Project> {
        let t = self.session.transport();
        let track = t
            .path()
            .filter(|p| {
                !t.reamp()
                    && !p.starts_with(self.home.join("takes"))
                    && !p.starts_with(self.home.join("Exports"))
                    && !t.decoding()
            })
            .ok_or(self.text("Cue a backing track first", "请先载入伴奏"))?;
        let mix = t.mix();
        Ok(Project {
            name,
            track: track.to_owned(),
            board: self.session.board().clone(),
            speed: mix.speed,
            tempo: mix.bpm,
            pitch: t.semitones(),
            beats: mix.beats,
            backing: mix.track,
            click: mix.click,
            region: t.region(),
            repeat: mix.repeat,
            cue: self.session.playback_position(),
        })
    }
    fn available_name(&self, text: &str) -> Result<String> {
        let value = name(text)?;
        if self.hub.prefs.projects.iter().any(|p| p.name == value) {
            return Err(self.text("Name already used", "项目名称已存在").into());
        }
        Ok(value)
    }
    fn project_at(&self, i: usize) -> Result<&Project> {
        if self.loading() || self.recording() || self.session.transport().decoding() {
            return Err(self
                .text(
                    "Finish recording or loading first",
                    "请先结束录音或等待载入完成",
                )
                .into());
        }
        self.hub
            .prefs
            .projects
            .get(i)
            .ok_or_else(|| "Unknown project".into())
    }
    pub fn rename_project(&mut self, i: usize, text: &str) -> Result<()> {
        let old = self.project_at(i)?.name.clone();
        if text.trim() == old {
            return Ok(());
        }
        let next = self.available_name(text)?;
        self.save_studio(|p| {
            p.link_takes(&old, Some(&next));
            p.projects[i].name = next;
        })
    }
    pub fn copy_project(&mut self, i: usize, text: &str) -> Result<()> {
        let mut copy = self.project_at(i)?.clone();
        copy.name = self.available_name(text)?;
        self.save_studio(|p| p.projects.push(copy))
    }
    pub fn delete_project(&mut self, i: usize) -> Result<()> {
        self.project_at(i)?;
        self.save_studio(|p| {
            let old = p.projects.remove(i);
            p.link_takes(&old.name, None);
        })?;
        self.hub.project = self
            .hub
            .project
            .filter(|&n| n != i)
            .map(|n| if n > i { n - 1 } else { n });
        Ok(())
    }
    pub fn new_project(&mut self, text: &str) -> Result<()> {
        let next = self.project_snapshot(self.available_name(text)?)?;
        let i = self.hub.prefs.projects.len();
        self.save_studio(|p| p.projects.push(next))?;
        self.hub.project = Some(i);
        Ok(())
    }
    pub(super) fn update_project(&mut self) -> Result<()> {
        let i = self.hub.project.ok_or("No active project")?;
        let next = self.project_snapshot(self.hub.prefs.projects[i].name.clone())?;
        self.save_studio(|p| p.projects[i] = next)?;
        self.message = self.text("Project saved", "已更新项目").into();
        Ok(())
    }
    pub(super) fn recall_project(&mut self, i: usize) -> Result<()> {
        self.load_project(i, None)
    }
    pub fn relink_project(&mut self, i: usize, path: PathBuf) -> Result<()> {
        self.writable_studio()?;
        if path.starts_with(self.home.join("takes"))
            || path.starts_with(self.home.join("Removed"))
            || !rifflumen::library::Category::Backing.accepts(&path)
        {
            return Err(self
                .text("Choose a backing audio file", "请选择伴奏音频文件")
                .into());
        }
        self.load_project(i, Some(path))
    }
    fn load_project(&mut self, i: usize, replacement: Option<PathBuf>) -> Result<()> {
        let mut p = self.project_at(i)?.clone();
        let relink = replacement.is_some();
        if let Some(path) = replacement {
            p.track = path
        }
        let missing = self
            .text(
                "Backing track missing. Choose Relink to locate it.",
                "伴奏文件缺失，请点「重新关联」选择文件。",
            )
            .to_owned();
        let too_short = self
            .text(
                "The saved loop or playhead exceeds this track's duration.",
                "伴奏过短，无法恢复原有的循环区间或播放位置。",
            )
            .to_owned();
        self.prepare(
            move |format| {
                if !p.track.is_file() {
                    return Err(missing.into());
                }
                let track = Track::load(&p.track, false)?;
                let (a, b) = p.region;
                if a < 0.
                    || (b != 0. && b <= a)
                    || a.max(b) > track.duration()
                    || (relink && p.cue > track.duration())
                {
                    return Err(too_short.into());
                }
                let tone = PreparedTone::new(p.board.clone(), format)?;
                Ok((p, tone, track))
            },
            move |r, (p, tone, track)| {
                if r.recording() || r.session.transport().decoding() {
                    return Err("Audio busy".into());
                }
                if r.hub
                    .prefs
                    .projects
                    .get(i)
                    .is_none_or(|stored| stored.name != p.name)
                {
                    return Err("Project changed".into());
                }
                if relink {
                    r.save_studio(|prefs| prefs.projects[i].track = p.track.clone())?;
                }
                let s = &mut r.session;
                s.cue_project(p.track, track)?;
                s.recall_prepared(tone, None)?;
                for (control, v) in [
                    (Control::Speed, p.speed as i16),
                    (Control::Tempo, p.tempo as i16),
                    (Control::Beats, p.beats as i16),
                    (Control::Click, p.click as i16),
                    (Control::Track, p.backing as i16),
                    (Control::Pitch, p.pitch as i16),
                ] {
                    s.set_practice(control, v);
                }
                s.set_region(p.region.0, p.region.1)?;
                if s.transport().mix().repeat != p.repeat {
                    s.toggle_repeat();
                }
                s.cue(p.cue.clamp(0., s.transport().duration()))?;
                r.hub.project = Some(i);
                r.recall_entry(None);
                r.set_page(Page::Practice);
                r.message = p.name;
                Ok(())
            },
        )
    }
}

impl Preferences {
    fn link_takes(&mut self, old: &str, new: Option<&str>) {
        for take in self.takes.values_mut().chain(self.removed.values_mut()) {
            if take.project.as_deref() == Some(old) {
                take.project = new.map(str::to_owned)
            }
        }
    }
}
