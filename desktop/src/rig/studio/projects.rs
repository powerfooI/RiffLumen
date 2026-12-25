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
                    && self
                        .hub
                        .preview
                        .as_ref()
                        .is_none_or(|d| !p.starts_with(d.path()))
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
    pub fn new_project(&mut self, text: &str) -> Result<()> {
        let value = name(text)?;
        if self.hub.prefs.projects.iter().any(|p| p.name == value) {
            return Err(self.text("Name already used", "项目名称已存在").into());
        }
        let next = self.project_snapshot(value)?;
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
        let p = self
            .hub
            .prefs
            .projects
            .get(i)
            .ok_or("Unknown project")?
            .clone();
        if self.recording() || self.session.transport().decoding() {
            return Err("Finish the current recording or import first".into());
        }
        self.prepare(
            move |format| {
                let track = Track::load(&p.track, false)?;
                let (a, b) = p.region;
                if a < 0. || (b != 0. && b <= a) || a.max(b) > track.duration() {
                    return Err("The saved loop no longer fits this track".into());
                }
                let tone = PreparedTone::new(p.board.clone(), format)?;
                Ok((p, tone, track))
            },
            move |r, (p, tone, track)| {
                if r.recording() || r.session.transport().decoding() {
                    return Err("Audio busy".into());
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
