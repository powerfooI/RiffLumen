//! Optional, immutable preset packs. A single scan populates both the ordinary
//! library and the pack browser. Only an explicit confirmation changes disk.
mod archive;
use super::*;
use archive::Pending;
use rifflumen::preset::Preset;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Clone, Copy)]
pub enum PackCommand {
    Show,
    Select(Option<usize>),
    Style(Option<Style>),
    Instrument(Option<Instrument>),
    Remove(usize),
    Confirm,
    Cancel,
}

#[derive(Serialize, Deserialize, PartialEq, Eq, Clone, Copy)]
pub enum Instrument {
    Electric,
    Acoustic,
    Bass,
}
#[derive(Serialize, Deserialize, PartialEq, Eq, Clone, Copy)]
pub enum Style {
    Clean,
    Drive,
    Lead,
    Heavy,
    Ambient,
}

#[derive(Serialize, Deserialize, PartialEq, Eq, Clone)]
pub struct Tags {
    pub instrument: Instrument,
    pub style: Style,
}
impl Tags {
    // Older packs have no tags. Make a best-effort classification from the
    // title and *active* pedals without changing the preset schema.
    fn infer(board: &Preset) -> Self {
        let name = board.name.to_lowercase();
        let has = |terms: &[&str]| terms.iter().any(|word| name.contains(word));
        let instrument = if has(&["bass", "贝斯", "貝斯", "stick", "cello"]) {
            Instrument::Bass
        } else if has(&[
            "acoustic",
            "piezo",
            "ac sim",
            "fingerstyle",
            "strumming",
            "12 string",
            "木吉他",
            "民谣",
            "原声",
            "jumbo",
            "om-style",
            "ga-style",
            "d-style",
            "hum bird",
            " aco",
            " ac ",
        ]) {
            Instrument::Acoustic
        } else {
            Instrument::Electric
        };
        let active = |kinds: &[Kind]| board.pedals().any(|p| p.enabled && kinds.contains(&p.kind));
        let style = if has(&["ambient", "pad", "space", "dream", "swell", "氛围", "空间"])
            || active(&[Kind::Swell])
        {
            Style::Ambient
        } else if has(&["lead", "solo", "shred", "主音", "独奏"]) {
            Style::Lead
        } else if has(&[
            "metal", "heavy", "fuzz", "djent", "8-string", "金属", "重型",
        ]) || active(&[Kind::Distortion])
        {
            Style::Heavy
        } else if has(&["crunch", "drive", "rock", "plexi", "blues", "过载", "失真"])
            || active(&[
                Kind::Overdrive,
                Kind::GreenDrive,
                Kind::Crunch,
                Kind::Strike,
                Kind::Brit2204,
            ])
            || board
                .pedals()
                .any(|p| p.enabled && p.kind == Kind::Stack && p.values[0] >= 50)
        {
            Style::Drive
        } else {
            Style::Clean
        };
        Self { instrument, style }
    }
}

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Pack {
    pub name: String,
    pub tones: BTreeMap<String, Tags>,
}

#[derive(Default)]
pub struct Packs {
    pub list: Vec<Pack>,
    pub pending: Option<Pending>,
    pub selected: Option<String>,
    pub style: Option<Style>,
    pub instrument: Option<Instrument>,
    pub active: bool,
}

impl Packs {
    pub(super) fn scan(home: &std::path::Path) -> Result<Vec<Pack>> {
        archive::scan(home)
    }

    pub fn tags(&self, entry: &Entry) -> Option<&Tags> {
        let Entry::File(file) = entry else {
            return None;
        };
        let folder = file.parent()?;
        if !folder.parent()?.ends_with(library::PACKS_FOLDER) {
            return None;
        }
        let name = folder.file_name()?.to_str()?;
        self.list
            .get(
                self.list
                    .binary_search_by(|p| p.name.as_str().cmp(name))
                    .ok()?,
            )?
            .tones
            .get(file.file_name()?.to_str()?)
    }

    pub(super) fn matches(&self, entry: &Entry) -> bool {
        if !self.active {
            return true;
        }
        let Entry::File(file) = entry else {
            return false;
        };
        self.selected
            .as_ref()
            .is_none_or(|name| file.parent().is_some_and(|p| p.ends_with(name)))
            && self.tags(entry).is_some_and(|tags| {
                self.style.is_none_or(|s| s == tags.style)
                    && self.instrument.is_none_or(|i| i == tags.instrument)
            })
    }
    fn select(&mut self, name: Option<String>) {
        self.active = true;
        self.selected = name;
        self.style = None;
        self.instrument = None;
    }
}

impl Rig {
    pub fn editable_preset(&self) -> bool {
        matches!(self.session.source(), Some(Entry::File(p)) if !p.starts_with(library::packs_dir(&self.home)))
    }

    fn check_pack_write(&self) -> Result<()> {
        if self.page != Page::Packs || !self.studio_writable() || self.needs_recovery() {
            return Err(self
                .text("Preset library is read-only", "预设资源库只读")
                .into());
        }
        Ok(())
    }

    pub fn import_pack(&mut self, path: PathBuf) -> Result<()> {
        self.check_pack_write()?;
        if self.packs.pending.is_some() {
            return Ok(());
        }
        self.preview.close();
        let home = self.home.clone();
        let error = self.text("Cannot import ZIP", "无法导入 ZIP");
        self.prepare(
            move |_| Pending::read(&home, &path).map_err(|e| format!("{error} · {e}").into()),
            |r, pending| {
                r.check_pack_write()?;
                r.packs.pending = Some(pending);
                Ok(())
            },
        )
    }

    pub(super) fn packs_action(&mut self, cmd: PackCommand) -> Result<()> {
        use PackCommand::*;
        if matches!(cmd, Show) {
            if !self.can_save() {
                return Err(self
                    .text("Finish routing edits first", "请先完成路由修改")
                    .into());
            }
            self.set_page(Page::Packs);
            self.change_category(Category::Preset, Tab::Local)?;
            self.packs.select(None);
            self.browser.query.clear();
        } else if self.page != Page::Packs {
            return Ok(());
        } else if matches!(cmd, Cancel) {
            self.packs.pending = None;
        } else if matches!(cmd, Confirm) {
            self.check_pack_write()?;
            let Some(pending) = self.packs.pending.take() else {
                return Ok(());
            };
            let name = pending.pack.name.clone();
            let removed = pending.removing();
            pending.commit(&self.home)?;
            self.browser.query.clear();
            self.entries.clear();
            self.packs.select((!removed).then_some(name.clone()));
            self.message = format!(
                "{} · {name}",
                if removed {
                    self.text("Removed", "已卸载")
                } else {
                    self.text("Installed", "已安装")
                }
            );
            return self.rescan();
        } else if self.packs.pending.is_none() {
            match cmd {
                Select(i) => {
                    let name = i
                        .and_then(|i| self.packs.list.get(i))
                        .map(|p| p.name.clone());
                    self.packs.select(name);
                    self.browser.query.clear();
                }
                Style(s) => self.packs.style = s,
                Instrument(i) => self.packs.instrument = i,
                Remove(i) => {
                    self.check_pack_write()?;
                    self.packs.pending = self.packs.list.get(i).cloned().map(Pending::removal);
                }
                _ => (),
            }
        }
        self.refilter();
        Ok(())
    }
}
