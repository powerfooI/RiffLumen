//! Desktop selections and actions. Session owns the board and all audio changes.
mod practice;
pub use practice::Jam;
use rifflumen::{
    editor::{Change, Edit, Global, Slot},
    i18n::Language,
    library::{self, Category, Entry},
    persistence::{Access, Overrides, Restored, Snapshot, Store},
    preset::{factory, Kind, FACTORY},
    session::{SaveOutcome, SaveTarget, Session, Shelf},
    Format, Result,
};
use std::{path::PathBuf, time::Instant};

pub const FORMAT: Format = Format {
    rate: 48_000,
    size: 128,
};

#[derive(Clone, Copy, PartialEq)]
pub enum Page {
    Parameters,
    Add(usize),
    Replace(Slot),
    Tuner,
    Diagnostics,
    Practice,
}

#[derive(Clone, Copy, PartialEq)]
pub enum Tab {
    Factory,
    Local,
    Favorites,
}

#[derive(Clone, Copy)]
pub enum Action {
    Listen,
    Bypass,
    Mute,
    Master(i32),
    Language,
    Tuner,
    Diagnostics,
    Practice,
    PracticeCommand(Jam),
    Calibrate,
    ApplyGain(Global),
    Gain(Global, i16),
    GainGesture(Global, bool),
    Route(bool, usize, usize),
    Select(Slot),
    Toggle(Slot),
    Duplicate(Slot),
    PickReplacement(Slot),
    Replace(Kind, Slot),
    Remove,
    Add(usize),
    Insert(Kind, Slot),
    Move(Slot, Slot),
    Gesture(usize, bool),
    SetValue(usize, i16),
    Reset,
    Blend(i16),
    Undo,
    Redo,
    Save,
    Open(usize),
    Favorite,
    Browse(Tab),
    Recover(bool),
    Back,
}

pub struct Rig {
    pub session: Session,
    pub selected: Option<Slot>,
    pub language: Language,
    pub tab: Tab,
    pub page: Page,
    pub entries: Vec<Entry>,
    pub shelf: Shelf,
    pub message: String,
    pub calibration: Calibration,
    home: PathBuf,
    compact: bool,
    store: Option<Store>,
}

#[derive(Clone, Copy, Default)]
pub enum Calibration {
    #[default]
    Idle,
    Measuring,
    Ready(rifflumen::audio::calibration::Report),
}

impl Rig {
    pub fn poll_calibration(&mut self) -> bool {
        if matches!(self.calibration, Calibration::Measuring) {
            if let Some(report) = self.session.calibration_report() {
                self.calibration = Calibration::Ready(report);
                return true;
            }
            if !self.session.is_monitoring() {
                self.calibration = Calibration::Idle;
                return true;
            }
        }
        false
    }

    pub fn suggested_gain(&self, gain: Global) -> Option<i16> {
        let Calibration::Ready(report) = self.calibration else {
            return None;
        };
        match gain {
            Global::Input => report.input_db(),
            Global::Level => report.level_db(self.session.board().level_db),
            Global::Blend => None,
        }
    }

    pub fn open(home: PathBuf, language: Option<Language>, preset: Option<usize>) -> Self {
        let board = factory(preset.unwrap_or(4));
        let (session, error) = match Session::discover(board.clone(), FORMAT, 0) {
            Ok(s) => (s, None),
            Err(e) => (Session::new(board, FORMAT, 0, vec![], vec![]), Some(e)),
        };
        let mut rig = Self::attach(session, home, language, preset.is_some());
        if let Some(e) = error {
            rig.message = rig.language.describe(e.as_ref());
        }
        rig
    }

    fn attach(
        mut session: Session,
        home: PathBuf,
        language: Option<Language>,
        board: bool,
    ) -> Self {
        let (store, loaded) = Store::open(
            &home,
            &mut session,
            Overrides {
                board,
                language: language.is_some(),
                gain: false,
            },
        );
        let mut rig = Self {
            session,
            selected: None,
            language: language.unwrap_or_default(),
            home,
            store: Some(store),
            page: Page::Parameters,
            tab: Tab::Factory,
            entries: (0..FACTORY.len()).map(Entry::Factory).collect(),
            shelf: Shelf::default(),
            compact: false,
            message: String::new(),
            calibration: Calibration::Idle,
        };
        match loaded {
            Ok(Some(state)) => rig.restore(state),
            Err(e) => rig.message = rig.language.resume_error(rig.language.describe(e.as_ref())),
            _ => {}
        }
        let lang = rig.language;
        match rig.store.as_ref().unwrap().access() {
            Access::Busy => rig.message = lang.session_busy().into(),
            Access::Deferred => rig.message = lang.recovery_pending().into(),
            Access::Unavailable(e) => rig.message = lang.home_readonly(e),
            _ => {}
        }
        if matches!(rig.session.source(), Some(Entry::File(_))) {
            if let Err(e) = rig.browse(Tab::Local) {
                rig.message = rig.language.describe(e.as_ref());
            }
        }
        rig.select_first();
        rig
    }

    fn restore(&mut self, state: Restored) {
        self.shelf = state.shelf;
        self.compact = state.compact;
        self.language = state.language.unwrap_or(self.language);
        if state.route_missing {
            self.message = self.language.route_missing().into();
        }
    }

    pub fn text(&self, en: &'static str, zh: &'static str) -> &'static str {
        if self.language == Language::Chinese {
            zh
        } else {
            en
        }
    }

    pub fn needs_recovery(&self) -> bool {
        self.store.as_ref().is_some_and(Store::needs_recovery)
    }
    pub fn pending(&self) -> bool {
        self.session.transport().decoding() || self.store.as_ref().is_some_and(Store::pending)
    }

    pub fn checkpoint(&mut self, edited: bool) -> Result<()> {
        if let Some(store) = &mut self.store {
            store.poll(
                Snapshot {
                    session: &self.session,
                    shelf: &self.shelf,
                    language: self.language,
                    compact: self.compact,
                },
                edited,
                Instant::now(),
            )?;
        }
        Ok(())
    }

    pub fn finish(&mut self) -> Result<()> {
        let stopped = self.session.stop();
        if let Some(store) = self.store.take() {
            store.finish(Snapshot {
                session: &self.session,
                shelf: &self.shelf,
                language: self.language,
                compact: self.compact,
            })?;
        }
        stopped
    }

    pub fn entry(&self) -> Option<Entry> {
        self.session.source().cloned()
    }

    fn browse(&mut self, tab: Tab) -> Result<()> {
        self.entries = match tab {
            Tab::Factory => (0..FACTORY.len()).map(Entry::Factory).collect(),
            Tab::Local => library::scan(&self.home, Category::Preset)?
                .into_iter()
                .map(Entry::File)
                .collect(),
            Tab::Favorites => {
                // The TUI shelf also contains models, cabinet IRs and removed files.
                let mut catalog = library::Catalog::open(&self.home, Category::Preset)?;
                catalog.filter_collection("", Some(self.shelf.favorites()));
                (0..catalog.len())
                    .filter_map(|i| catalog.get(i).cloned())
                    .collect()
            }
        };
        self.tab = tab;
        Ok(())
    }

    fn select_first(&mut self) {
        let board = self.session.board();
        let slots = board
            .lanes
            .iter()
            .enumerate()
            .flat_map(|(lane, chain)| (0..chain.len()).map(move |index| Slot { lane, index }));
        self.selected = slots.min_by_key(|slot| {
            !matches!(
                slot.pedal(board).unwrap().kind,
                Kind::Brit2204 | Kind::Stack | Kind::Crunch | Kind::Strike
            )
        });
    }

    fn set_page(&mut self, page: Page) {
        if (page == Page::Tuner) != self.session.transport().mix().tuner {
            self.session.toggle_tuner();
        }
        if page != Page::Diagnostics {
            self.calibration = Calibration::Idle;
        }
        self.page = page;
    }

    pub fn set_exact(&mut self, index: usize, text: &str) -> Result<()> {
        let fx = self
            .selected
            .and_then(|s| s.pedal(self.session.board()))
            .ok_or("Missing effect")?;
        let spec = fx.kind.parameters().get(index).ok_or("Missing parameter")?;
        let off = fx.kind.off_value(index);
        let disable = text.trim().eq_ignore_ascii_case("off");
        let v = if disable {
            off
        } else {
            text.trim().parse::<i16>().ok()
        };
        let Some(value) =
            v.filter(|n| (spec.min..=spec.max).contains(n) && (disable || Some(*n) != off))
        else {
            return Err(self
                .text(
                    "Enter a whole number within the range.",
                    "请输入范围内的整数。",
                )
                .into());
        };
        self.act(Action::SetValue(index, value))
    }
    pub fn save_named(&mut self, name: &str, rename: bool) -> Result<()> {
        let name = name.trim();
        if name.is_empty() || name.len() > 160 || !name.chars().all(SaveTarget::allows_name_char) {
            return Err(self
                .text(
                    "Use letters, numbers, spaces, - or _ (up to 160 bytes).",
                    "请使用字母、汉字、数字、空格、- 或 _，最多 160 字节。",
                )
                .into());
        }
        let path = if rename {
            self.session
                .rename_preset(&self.home, name, &mut self.shelf)?
        } else {
            match self
                .session
                .save_as(&self.home, name, SaveTarget::Preset, false)?
            {
                SaveOutcome::Written(path) => path,
                SaveOutcome::NeedsConfirmation => {
                    return Err(rifflumen::Diagnostic::PresetNameTaken.into());
                }
            }
        };
        self.shelf.visit(Entry::File(path));
        self.browse(Tab::Local)?;
        self.message = if rename {
            format!("{}  {name}", self.text("Renamed to", "已重命名为"))
        } else {
            self.language.saved(name)
        };
        self.checkpoint(true)
    }
    pub fn overwrite(&mut self) -> Result<()> {
        let path = self.session.overwrite_preset(&self.home)?;
        self.shelf.visit(Entry::File(path));
        self.message = self.language.saved(&self.session.board().name);
        self.checkpoint(true)
    }
    fn save_copy(&mut self) -> Result<()> {
        let name: String = self
            .session
            .board()
            .name
            .chars()
            .filter(|c| SaveTarget::allows_name_char(*c))
            .collect();
        // Strip only a generated suffix on a saved copy. Factory names such
        // as "Brit 2204" and the first copy of a named preset stay intact.
        let name = name.trim();
        let name = match (self.session.source(), name.rsplit_once(' ')) {
            (Some(Entry::File(path)), Some((stem, n)))
                if (2..=3).contains(&n.len())
                    && n.bytes().all(|c| c.is_ascii_digit())
                    && path.file_stem().is_some_and(|s| s == name)
                    && self
                        .home
                        .join("presets")
                        .join(format!("{stem} 01.json"))
                        .is_file() =>
            {
                stem
            }
            _ => name,
        };
        let base = if name.trim().is_empty() {
            "Preset"
        } else {
            &name[..name.floor_char_boundary(156)]
        };
        for i in 1..=999 {
            let title = format!("{base} {i:02}");
            if let SaveOutcome::Written(path) =
                self.session
                    .save_as(&self.home, &title, SaveTarget::Preset, false)?
            {
                self.shelf.visit(Entry::File(path));
                self.browse(Tab::Local)?;
                self.message = self.language.saved(title);
                return Ok(());
            }
        }
        Err(self.text("No free copy name", "没有可用的副本名称").into())
    }

    pub fn act(&mut self, action: Action) -> Result<()> {
        use Action::*;
        if self.needs_recovery() && !matches!(action, Recover(_) | Language) {
            return Ok(());
        }
        self.message.clear();
        if matches!(
            action,
            Listen | Bypass | Route(..) | Undo | Redo | Gain(..) | Toggle(_) | Move(..)
        ) {
            self.calibration = Calibration::Idle;
        }
        let session = &mut self.session;
        if !matches!(
            action,
            SetValue(..) | Gesture(..) | GainGesture(..) | Gain(..)
        ) {
            session.finish_parameter_edit();
        }
        match action {
            Listen => {
                if session.is_monitoring() {
                    session.stop()?
                } else {
                    session.start()?
                }
            }
            Bypass => session.set_bypassed(!session.bypassed()),
            Mute => session.set_muted(!session.muted()),
            Master(step) => session.set_master_db(session.master_db() + step),
            Language => self.language.toggle(),
            Tuner => self.set_page(if self.page == Page::Tuner {
                Page::Parameters
            } else {
                Page::Tuner
            }),
            Practice => self.set_page(if self.page == Page::Practice {
                Page::Parameters
            } else {
                Page::Practice
            }),
            PracticeCommand(cmd) => return self.jam(cmd),
            Diagnostics => self.set_page(if self.page == Page::Diagnostics {
                Page::Parameters
            } else {
                Page::Diagnostics
            }),
            Calibrate => {
                session.begin_calibration()?;
                self.calibration = Calibration::Measuring;
            }
            ApplyGain(gain) => {
                if let Some(value) = self.suggested_gain(gain) {
                    self.session.edit(Edit::Global(gain, Change::Set(value)))?;
                    self.calibration = Calibration::Idle;
                }
            }
            GainGesture(gain, true) => session.begin_global_edit(gain),
            GainGesture(_, false) => session.finish_parameter_edit(),
            Gain(gain, value) => {
                session.edit(Edit::Global(gain, Change::Set(value)))?;
            }
            Route(input, device, channel) => {
                if input {
                    session.select_input(device, Some(channel))?
                } else {
                    session.select_output(device, Some(channel))?
                }
            }
            Browse(tab) => self.browse(tab)?,
            Back => self.set_page(Page::Parameters),
            Open(i) => {
                let Some(entry) = self.entries.get(i).cloned() else {
                    return Ok(());
                };
                let board = match &entry {
                    Entry::Factory(n) => factory(*n),
                    Entry::File(path) => library::load(path)?,
                };
                session.recall_from(board, Some(entry.clone()))?;
                self.shelf.visit(entry);
                self.select_first();
                if self.page != Page::Practice {
                    self.set_page(Page::Parameters);
                }
            }
            Favorite => {
                if let Some(entry) = self.entry() {
                    self.shelf.toggle_favorite(entry);
                    if self.tab == Tab::Favorites {
                        self.browse(self.tab)?;
                    }
                }
            }
            Save => self.save_copy()?,
            Recover(accept) => {
                let Some(store) = &mut self.store else {
                    return Ok(());
                };
                if accept {
                    let state = store.recover(session)?;
                    let protected = matches!(store.access(), Access::Protected);
                    self.restore(state);
                    self.select_first();
                    if protected {
                        self.message = self
                            .text(
                                "Read only · Save a copy to keep edits",
                                "只读会话 · 请保存副本以保留修改",
                            )
                            .into();
                    }
                } else {
                    store.discard()?;
                }
            }
            Toggle(slot) => {
                session.edit(Edit::Toggle(slot))?;
            }
            Select(slot) => {
                if slot.pedal(session.board()).is_some() {
                    self.selected = Some(slot);
                    self.set_page(Page::Parameters);
                }
            }
            Add(lane) => {
                let at = Slot {
                    lane,
                    index: session.board().lanes.get(lane).ok_or("Unknown lane")?.len(),
                };
                at.check_insert(session.board())?;
                self.set_page(Page::Add(lane));
            }
            Insert(kind, at) => {
                session.edit(Edit::Insert { at, kind })?;
                self.selected = Some(at);
                self.set_page(Page::Parameters);
            }
            Move(from, to) => {
                session.edit(Edit::Move { from, to })?;
                self.selected = Some(from.destination(to));
                self.set_page(Page::Parameters);
            }
            Duplicate(slot) => {
                session.edit(Edit::Duplicate(slot))?;
                self.selected = Some(Slot {
                    index: slot.index + 1,
                    ..slot
                });
                self.set_page(Page::Parameters);
            }
            PickReplacement(slot) => {
                if slot.pedal(session.board()).is_some() {
                    self.selected = Some(slot);
                    self.set_page(Page::Replace(slot));
                }
            }
            Replace(kind, slot) => {
                session.edit(Edit::Replace { slot, kind })?;
                self.selected = Some(slot);
                self.set_page(Page::Parameters);
            }
            Remove => {
                if let Some(slot) = self.selected {
                    session.edit(Edit::Remove(slot))?;
                    if slot.pedal(session.board()).is_none() {
                        self.select_first();
                    }
                }
            }
            Gesture(parameter, begin) => {
                if let (true, Some(slot)) = (begin, self.selected) {
                    session.begin_parameter_edit(slot, parameter);
                } else {
                    session.finish_parameter_edit();
                }
            }
            SetValue(parameter, value) => {
                if let Some(slot) = self.selected {
                    session.edit(Edit::Parameter {
                        slot,
                        parameter,
                        change: Change::Set(value),
                    })?;
                }
            }
            Blend(steps) => {
                session.edit(Edit::Global(Global::Blend, Change::Steps(steps)))?;
            }
            Reset => {
                if let Some(slot) = self.selected {
                    let count = slot
                        .pedal(session.board())
                        .ok_or("Missing effect")?
                        .kind
                        .parameters()
                        .len();
                    session.edit_many((0..count).map(|parameter| Edit::Parameter {
                        slot,
                        parameter,
                        change: Change::Reset,
                    }))?;
                }
            }
            Undo | Redo => {
                let picker = matches!(self.page, Page::Replace(_));
                if matches!(action, Undo) {
                    session.undo()?
                } else {
                    session.redo()?
                }
                if self
                    .selected
                    .is_none_or(|s| s.pedal(session.board()).is_none())
                {
                    self.select_first();
                }
                if picker {
                    self.set_page(Page::Parameters);
                }
            }
        }
        self.checkpoint(true)
    }
}

#[cfg(test)]
mod tests;
