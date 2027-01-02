//! Desktop selections and actions. Session owns the board and all audio changes.
mod analyzer;
mod assets;
mod cabinet;
pub use cabinet::{CabCommand, CabDraft};
mod browser;
pub(crate) mod format;
mod instruments;
pub use instruments::InstrumentEdit;
mod loading;
mod looper;
mod matching;
pub use matching::{ListenCommand, Listening, MatchMode};
mod midi;
pub use looper::LoopCommand;
pub use midi::MidiCommand;
mod packs;
mod practice;
mod preview;
pub use packs::{Instrument, PackCommand, Style, Tags};
pub use preview::PreviewCommand;
mod routing;
mod slots;
mod stage;
mod studio;
pub use practice::Jam;
use rifflumen::dsp::locks::Lock;
use rifflumen::{
    editor::{Change, Edit, Global, RouteControl, Slot},
    i18n::Language,
    library::{self, Category, Entry},
    persistence::{Access, Overrides, Restored, Snapshot, Store},
    preset::{factory, Kind, FACTORY},
    session::{HistoryStep, SaveOutcome, SaveTarget, Session, Shelf},
    Format, Result,
};
pub use slots::ProgramSlot;
pub use stage::Cue;
use std::{path::PathBuf, time::Instant};
pub(crate) use studio::Project;
pub use studio::{Command, Hub, Panel, Sound};

pub const FORMAT: Format = Format {
    rate: 48_000,
    size: 128,
};

#[derive(Clone, Copy, PartialEq)]
pub enum Page {
    Hub(Panel),
    Parameters,
    Looper,
    Midi,
    Compare,
    ToneMatch,
    Scenes,
    Setlist,
    Live,
    Add(usize),
    Replace(Slot),
    Tuner,
    Locks,
    Instruments,
    Audio,
    Diagnostics,
    Practice,
    Asset(Slot, bool),
    Routing,
    Slots,
    Packs,
}

impl Page {
    fn is_settings_tab(self) -> bool {
        matches!(
            self,
            Self::Hub(Panel::Setup | Panel::Latency)
                | Self::Audio
                | Self::Instruments
                | Self::Locks
        )
    }

    pub fn is_settings(self) -> bool {
        self == Self::Hub(Panel::Settings) || self.is_settings_tab()
    }
}

#[derive(Clone, Copy, PartialEq)]
pub enum Tab {
    Factory,
    Local,
    Favorites,
    Recent,
}

#[derive(Clone, Copy)]
pub enum Action {
    Hub(Command),
    Stage(Cue),
    Loop(LoopCommand),
    Midi(MidiCommand),
    Listen,
    Bypass,
    Mute,
    Master(i32),
    Language,
    Tuner,
    Diagnostics,
    Locks,
    ToggleLock(Lock),
    LockValue(Lock, usize, i16),
    UnlockAll,
    Audio,
    StudioSettings,
    Instruments,
    LoadInstrument(usize),
    InspectInstrument(usize),
    InstrumentTone(usize, rifflumen::session::InstrumentTone),
    Compensation(usize, i16),
    FlatCompensation,
    DraftFormat(Format),
    ApplyFormat,
    Practice,
    PracticeCommand(Jam),
    Calibrate,
    ApplyGain(Global),
    Gain(Global, i16),
    GainGesture(Global, bool),
    Route(bool, usize, usize),
    Select(Slot),
    Toggle(Slot),
    PickResponse(Slot, bool),
    Duplicate(Slot),
    PickReplacement(Slot),
    Replace(Kind, Slot),
    Remove,
    Add(usize),
    Insert(Kind, Slot),
    Move(Slot, Slot),
    Gesture(usize, bool),
    SetValue(usize, i16),
    Band(usize),
    Filter(rifflumen::dsp::peq::Voicing),
    HoldPeaks,
    ListenBand,
    EqPoint(Slot, usize, [i16; 2]),
    Reset,
    RestorePedal(Slot),
    Blend(i16),
    Undo,
    Redo,
    Save,
    Open(usize),
    Favorite,
    Browse(Tab),
    Packs(PackCommand),
    Preview(PreviewCommand),
    Category(Category),
    Refresh,
    Help,
    Star(usize),
    PickAsset(Kind, Option<(Slot, bool)>),
    Cabinet(CabCommand),
    StepModel(bool),
    MatchPreview,
    UseAsset(bool),
    AssetTarget(Slot, bool),
    EndAudition(bool),
    Routing,
    Draft(RouteControl, Change),
    ApplyRoute,
    Merge(bool),
    Slots,
    ReadSlot(usize),
    WriteSlot(usize),
    Recover(bool),
    Back,
}

pub struct Rig {
    pub hub: Hub,
    pub session: Session,
    pub stage: stage::Stage,
    pub matching: matching::Matching,
    pub midi: midi::Midi,
    pub selected: Option<Slot>,
    pub band: usize,
    pub analyzer: analyzer::Analyzer,
    pub language: Language,
    pub tab: Tab,
    pub packs: packs::Packs,
    pub preview: preview::Preview,
    pub browser: browser::Browser,
    pub asset: Option<PathBuf>,
    pub match_preview: bool,
    pub preview_trim: Option<f32>,
    pub cab: Option<CabDraft>,
    preview_ir: Option<tempfile::TempPath>,
    pub draft: Option<rifflumen::preset::Preset>,
    pub slots: [ProgramSlot; library::PLUGIN_SLOTS],
    pub audition: Option<rifflumen::session::Audition>,
    job: Option<loading::Job>,
    pub page: Page,
    previous_page: Page,
    muted_before_tuning: bool,
    pub proposed: Format,
    pub entries: Vec<Entry>,
    pub shelf: Shelf,
    pub instrument_focus: Option<usize>,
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
        let first = preset.is_none()
            && !home.join("session.json").exists()
            && !home.join("recovery.json").exists();
        let board = factory(preset.unwrap_or(if first { 0 } else { 4 }));
        let (session, error) = match Session::discover(board.clone(), FORMAT, 0) {
            Ok(s) => (s, None),
            Err(e) => (Session::new(board, FORMAT, 0, vec![], vec![]), Some(e)),
        };
        let mut rig = Self::attach(session, home, language, preset.is_some());
        if preset.is_none() {
            rig.start_page(first);
        }
        if let Some(e) = error {
            rig.message = rig.language.describe(e.as_ref());
        }
        rig
    }

    // Never start the transport or silently repair files on launch.
    fn start_page(&mut self, first: bool) {
        if self.needs_recovery() || self.offer_recording_recovery() {
            return;
        }
        if first {
            self.set_page(Page::Hub(Panel::Setup));
        } else if self.hub.prefs.resume.is_some() && self.message.is_empty() {
            self.set_page(Page::Hub(Panel::Projects));
        }
    }

    pub(crate) fn attach(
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
                ..Default::default()
            },
        );
        let mut rig = Self {
            hub: Hub::read(&home),
            instrument_focus: None,
            proposed: session.format(),
            session,
            stage: Default::default(),
            matching: Default::default(),
            midi: Default::default(),
            selected: None,
            band: 0,
            analyzer: Default::default(),
            language: language.unwrap_or_default(),
            home,
            store: Some(store),
            page: Page::Parameters,
            previous_page: Page::Parameters,
            muted_before_tuning: false,
            tab: Tab::Factory,
            packs: Default::default(),
            preview: Default::default(),
            browser: Default::default(),
            asset: None,
            cab: None,
            match_preview: false,
            preview_trim: None,
            preview_ir: None,
            draft: None,
            slots: Default::default(),
            audition: None,
            job: None,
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
        if !rig.needs_recovery() {
            rig.schedule_levels(false);
        }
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
        self.preview.preparing()
            || self.preview.playing()
            || self
                .matching
                .listening
                .as_ref()
                .is_some_and(Listening::playing)
            || self.hub.save_at.is_some()
            || self.hub.recovering()
            || self.browser.scanning()
            || self.analyzing_cab()
            || self.stage.measure_at.is_some()
            || self.session.comparison().pending()
            || self.loading()
            || self.session.transport().decoding()
            || self.store.as_ref().is_some_and(Store::pending)
    }

    pub fn checkpoint(&mut self, edited: bool) -> Result<()> {
        self.remember_practice(false)?;
        self.flush_mix(self.page != Page::Hub(Panel::Mixer))?;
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
        self.preview.close();
        self.hub.render_progress = None;
        let practice = self.remember_practice(true);
        let stopped = self.session.stop();
        let saved = self.flush_mix(true);
        if let Some(store) = self.store.take() {
            store.finish(Snapshot {
                session: &self.session,
                shelf: &self.shelf,
                language: self.language,
                compact: self.compact,
            })?;
        }
        stopped.and(saved).and(practice)
    }

    pub fn entry(&self) -> Option<Entry> {
        self.session.source().cloned()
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
                Kind::Brit2204 | Kind::Stack | Kind::Crunch | Kind::Strike | Kind::Nam
            )
        });
    }

    pub fn live_tuner(&self) -> bool {
        self.page == Page::Tuner && self.previous_page == Page::Live
    }

    // Back follows the page hierarchy. Only pages with multiple entry points
    // need to remember where they were opened.
    pub fn back_page(&self) -> Page {
        match self.page {
            page if page.is_settings_tab() => Page::Hub(Panel::Settings),
            Page::Diagnostics if self.previous_page.is_settings() => self.previous_page,
            Page::Asset(..) if matches!(self.previous_page, Page::Add(_) | Page::Replace(_)) => {
                self.previous_page
            }
            Page::Tuner if self.live_tuner() => Page::Live,
            Page::ToneMatch => Page::Compare,
            Page::Hub(Panel::Versions) => Page::Hub(Panel::Mixer),
            Page::Hub(Panel::Mixer) if self.hub.mixer_from_projects => Page::Hub(Panel::Projects),
            Page::Hub(panel) if panel.is_practice() => Page::Practice,
            _ => Page::Parameters,
        }
    }

    fn set_page(&mut self, page: Page) {
        if page != self.page {
            // Moving the file target stays in the same picker, even across lanes.
            if !matches!((self.page, page), (Page::Asset(..), Page::Asset(..))) {
                self.previous_page = self.page;
            }
            self.preview.close();
            if self.page == Page::Packs {
                self.packs.pending = None;
                self.packs.active = false;
                self.refilter();
            }
        }
        // Rendering another version can reselect a take inside the same mixer.
        if page == Page::Hub(Panel::Mixer)
            && !matches!(self.page, Page::Hub(Panel::Mixer | Panel::Versions))
        {
            self.hub.mixer_from_projects = self.page == Page::Hub(Panel::Projects);
        }
        if page != Page::Practice {
            if let Err(e) = self.remember_practice(true) {
                self.message = self.language.describe(e.as_ref());
            }
            self.hub.ladder = None;
        }
        self.hub.armed = false;
        self.hub.confirm = false;
        let tuning = page == Page::Tuner;
        if tuning != self.session.transport().mix().tuner {
            // Only the monitor output is muted. The tuner still reads the dry input.
            if tuning {
                self.muted_before_tuning = self.session.muted();
                self.session.set_muted(true);
            }
            self.session.toggle_tuner();
            if !tuning {
                self.session.set_muted(self.muted_before_tuning);
            }
        }
        if !matches!(page, Page::Diagnostics | Page::Hub(Panel::Setup)) {
            self.calibration = Calibration::Idle;
        }
        if page != Page::Routing {
            self.draft = None;
        }
        self.midi.controller.learn = None;
        self.cab = None;
        if self.page == Page::ToneMatch && page != Page::ToneMatch {
            self.matching.clear_review();
        }
        self.page = page;
    }

    /// Only compare the same position and source. Never restore a different
    /// model, change a scene snapshot or replace controller bindings.
    pub fn saved_pedal(&self, slot: Slot) -> Option<&rifflumen::preset::Pedal> {
        let fx = slot.pedal(self.session.board())?;
        let saved = slot.pedal(self.session.saved())?;
        (saved.kind == fx.kind && saved.file == fx.file && saved.capture == fx.capture)
            .then_some(saved)
    }
    pub fn pedal_changed(&self, slot: Slot) -> bool {
        slot.pedal(self.session.board())
            .zip(self.saved_pedal(slot))
            .is_some_and(|(fx, p)| {
                fx.values != p.values
                    || fx.enabled != p.enabled
                    || fx.voicing != p.voicing
                    || fx.pick_response != p.pick_response
            })
    }

    pub fn set_exact(&mut self, index: usize, text: &str) -> Result<()> {
        let fx = self
            .selected
            .and_then(|s| s.pedal(self.session.board()))
            .ok_or("Missing effect")?;
        let spec = fx.kind.parameters().get(index).ok_or("Missing parameter")?;
        if fx.kind == Kind::Peq && spec.unit == "×0.1" {
            let q = text
                .trim()
                .parse::<f32>()
                .ok()
                .filter(|v| (0.2..=10.).contains(v))
                .ok_or_else(|| {
                    self.text("Enter Q from 0.2 to 10.", "请输入 0.2 到 10 之间的 Q 值。")
                })?;
            return self.act(Action::SetValue(index, (q * 10.).round() as i16));
        }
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
    pub fn can_save(&self) -> bool {
        !self.loading()
            && self.audition.is_none()
            && self
                .draft
                .as_ref()
                .is_none_or(|draft| draft == self.session.board())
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
        self.schedule_levels(false);
        self.show_saved()?;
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
                self.show_saved()?;
                self.message = self.language.saved(title);
                return Ok(());
            }
        }
        Err(self.text("No free copy name", "没有可用的副本名称").into())
    }

    fn change_gain(&mut self, gain: Global, value: i16) -> Result<()> {
        let mut locks = self.session.locks();
        if gain == Global::Input && locks.get(Lock::Input).is_some() {
            locks.set(Lock::Input, Some([value, 0, 0]))?;
            self.session.set_locks(locks)?;
        } else {
            self.session.edit(Edit::Global(gain, Change::Set(value)))?;
        }
        Ok(())
    }

    pub fn act(&mut self, action: Action) -> Result<()> {
        if self.hub.probing && self.loading() {
            return Ok(());
        }
        if self.hub.loop_connected
            && matches!(action, Action::Listen)
            && !self.session.is_monitoring()
        {
            self.set_page(Page::Hub(Panel::Latency));
            return Err(self
                .text(
                    "Disconnect the loopback cable and confirm before monitoring.",
                    "请拔掉回路线并确认，再开启监听。",
                )
                .into());
        }
        // Keep Space and the two monitor buttons consistent. A failed
        // attempt must not cancel automatic rediscovery or stop a preview.
        if matches!(action, Action::Listen)
            && !self.session.is_monitoring()
            && (self.page == Page::Hub(Panel::Setup) || self.hub.recovering())
            && self.sound_status() != Sound::Ready
        {
            return Ok(());
        }
        if matches!(action, Action::Route(..) | Action::Listen) {
            self.hub.reset_watch();
            self.hub.armed = false;
        }
        use Action::*;
        if matches!(action, Back) && self.preview.entry.is_some() {
            self.preview.close();
            return Ok(());
        }
        if !matches!(
            action,
            Preview(_) | Master(_) | Mute | Language | Star(_) | Favorite
        ) {
            let keep_pin = matches!(
                action,
                Packs(PackCommand::Select(_) | PackCommand::Style(_) | PackCommand::Instrument(_))
            );
            let pinned = self.preview.pinned.take();
            self.preview.close();
            if keep_pin {
                self.preview.pinned = pinned;
            }
        }
        if let Preview(cmd) = action {
            self.message.clear();
            return self.preview_action(cmd);
        }
        if !matches!(action, Stage(Cue::Review(_)) | Mute | Master(_) | Language) {
            if let Some(l) = &mut self.matching.listening {
                l.stop();
            }
        }
        if self.hub.listening.is_some()
            && !matches!(
                action,
                Hub(Command::Preview
                    | Command::Compare(_)
                    | Command::Level(..)
                    | Command::Mute(_)
                    | Command::Solo(_)
                    | Command::Offset(_)
                    | Command::Reset
                    | Command::Star)
                    | Master(_)
                    | Mute
                    | Language
            )
        {
            self.stop_sample()?;
        }
        if self.needs_recovery() && !matches!(action, Recover(_) | Language) {
            return Ok(());
        }
        if self.audition.is_some()
            && !matches!(
                action,
                EndAudition(_) | StepModel(_) | Master(_) | Mute | Listen
            )
        {
            return Ok(());
        }
        if self.loading()
            && self.audition.is_some()
            && matches!(action, EndAudition(false) | Listen)
        {
            self.cancel_load();
            self.finish_audition(false)?;
            if matches!(action, EndAudition(false)) {
                return Ok(());
            }
        }
        if self.loading()
            && self.matching.progress.is_some()
            && matches!(action, PracticeCommand(_))
        {
            return Ok(());
        }
        if self.loading()
            && !(matches!(action, Listen) && self.session.is_monitoring())
            && !matches!(
                action,
                Master(_)
                    | Mute
                    | PracticeCommand(_)
                    | Language
                    | Browse(_)
                    | Refresh
                    | Star(_)
                    | Favorite
            )
        {
            if matches!(action, Back) {
                self.cancel_load();
            } else {
                return Err(self
                    .text(
                        "Preparing audio. Esc cancels.",
                        "正在准备音频，按 Esc 取消。",
                    )
                    .into());
            }
        }
        if matches!(
            action,
            Save | Midi(MidiCommand::Panel) | Loop(LoopCommand::Panel)
        ) && !self.can_save()
        {
            return Err(self
                .text(
                    "Apply or cancel the routing changes first.",
                    "请先应用或取消路由修改。",
                )
                .into());
        }
        if matches!(action, Listen) && self.audition.is_some() {
            self.finish_audition(false)?;
        }
        self.message.clear();
        if matches!(
            action,
            Listen
                | Bypass
                | Route(..)
                | Undo
                | Redo
                | Gain(..)
                | Toggle(_)
                | PickResponse(..)
                | Move(..)
        ) {
            self.calibration = Calibration::Idle;
        }
        if matches!(action, Back) && self.listening().is_some_and(|l| l.open) {
            return self.review_action(ListenCommand::Panel);
        }
        let session = &mut self.session;
        if !matches!(
            action,
            SetValue(..) | EqPoint(..) | Gesture(..) | GainGesture(..) | Gain(..)
        ) {
            session.finish_parameter_edit();
        }
        if !matches!(action, Midi(_)) {
            self.midi.controller.learn = None;
        }
        match action {
            Midi(cmd) => {
                self.midi_command(cmd)?;
                return if matches!(cmd, MidiCommand::Assign(..) | MidiCommand::Capture(_)) {
                    self.checkpoint(true)
                } else {
                    Ok(())
                };
            }
            Hub(cmd) => return self.hub_command(cmd),
            Loop(cmd) => return self.loop_command(cmd),
            Stage(cue @ Cue::Review(_)) => return self.cue(cue),
            Stage(cue) => self.cue(cue)?,
            Listen => {
                self.calibration = Calibration::Idle;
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
                self.back_page()
            } else {
                Page::Tuner
            }),
            Practice => self.set_page(if self.page == Page::Practice {
                Page::Parameters
            } else {
                Page::Practice
            }),
            PracticeCommand(cmd) => return self.jam(cmd),
            Locks => self.set_page(Page::Locks),
            Instruments => self.set_page(Page::Instruments),
            LoadInstrument(i) => self.load_instrument(i)?,
            InspectInstrument(i) => {
                if i < self.shelf.instruments.entries().len() {
                    self.instrument_focus = Some(i);
                }
            }
            InstrumentTone(i, tone) => self.shelf.instruments.set_tone(i, tone)?,
            Compensation(..) | FlatCompensation => {
                let mut locks = session.locks();
                let mut gains = locks.compensation();
                if let Compensation(i, value) = action {
                    *gains.get_mut(i).ok_or("Invalid instrument EQ band")? = value;
                } else {
                    gains = [0; 4];
                }
                locks.set_compensation(gains)?;
                session.set_locks(locks)?;
                self.calibration = Calibration::Idle;
            }
            StudioSettings => self.set_page(if self.page.is_settings() {
                Page::Parameters
            } else {
                Page::Hub(Panel::Settings)
            }),
            Audio => {
                self.proposed = session.format();
                self.set_page(Page::Audio);
            }
            DraftFormat(next) if self.page == Page::Audio => self.proposed = next,
            ApplyFormat if self.page == Page::Audio => return self.apply_format(),
            DraftFormat(_) | ApplyFormat => return Ok(()),
            UnlockAll => {
                let mut locks = session.locks();
                for slot in Lock::ALL {
                    locks.set(slot, None)?;
                }
                session.set_locks(locks)?;
            }
            ToggleLock(lock) => {
                let mut locks = session.locks();
                locks.set(
                    lock,
                    locks
                        .get(lock)
                        .is_none()
                        .then(|| lock.source(session.board())),
                )?;
                session.set_locks(locks)?;
            }
            LockValue(key, i, value) => {
                let mut locks = session.locks();
                if let Some(mut v) = locks.get(key) {
                    if i < key.parameters().len() {
                        v[i] = value;
                        locks.set(key, Some(v))?;
                        session.set_locks(locks)?;
                    }
                }
            }
            Diagnostics => self.set_page(if self.page == Page::Diagnostics {
                self.back_page()
            } else {
                Page::Diagnostics
            }),
            Calibrate => {
                session.begin_calibration()?;
                self.calibration = Calibration::Measuring;
            }
            ApplyGain(gain) => {
                if let Some(value) = self.suggested_gain(gain) {
                    self.change_gain(gain, value)?;
                    self.calibration = Calibration::Idle;
                }
            }
            GainGesture(gain, true) => session.begin_global_edit(gain),
            GainGesture(_, false) => session.finish_parameter_edit(),
            Gain(gain, value) => {
                self.change_gain(gain, value)?;
            }
            Route(input, device, channel) => {
                self.calibration = Calibration::Idle;
                if input {
                    session.select_input(device, Some(channel))?
                } else {
                    session.select_output(device, Some(channel))?
                }
            }
            Preview(_) => unreachable!(),
            Packs(cmd) => return self.packs_action(cmd),
            Back if self.packs.pending.is_some() => self.packs.pending = None,
            Back if self.cab.is_some() => self.cab = None,
            Browse(tab) => {
                if self.page == Page::Packs {
                    self.set_page(Page::Parameters);
                }
                self.browse(tab)?;
            }
            Category(category) => {
                if self.page == Page::Packs {
                    self.set_page(Page::Parameters);
                }
                if matches!(
                    category,
                    library::Category::Model | library::Category::Cabinet
                ) {
                    self.pick_asset(
                        if category == library::Category::Model {
                            Kind::Nam
                        } else {
                            Kind::Ir
                        },
                        None,
                    )?;
                } else {
                    if matches!(self.page, Page::Asset(..)) {
                        self.set_page(Page::Parameters);
                    }
                    self.change_category(
                        category,
                        if category == library::Category::Preset {
                            Tab::Factory
                        } else {
                            Tab::Local
                        },
                    )?;
                }
            }
            Refresh => self.rescan()?,
            Help => return Ok(()),
            Star(i) => {
                if let Some(entry) = self.entries.get(i).cloned() {
                    self.shelf.toggle_favorite(entry);
                    self.refilter();
                }
            }
            PickAsset(kind, at) => self.pick_asset(kind, at)?,
            AssetTarget(slot, replace) => {
                if matches!(self.page, Page::Asset(..))
                    && slot.lane < 3
                    && slot.index + usize::from(replace) <= session.board().lanes[slot.lane].len()
                {
                    self.set_page(Page::Asset(slot, replace));
                }
            }
            Cabinet(cmd) => return self.cab_command(cmd),
            StepModel(forward) => return self.step_model(forward),
            MatchPreview => self.match_preview ^= true,
            UseAsset(preview) => self.apply_asset(preview, self.asset.clone())?,
            EndAudition(keep) => self.finish_audition(keep)?,
            Routing => {
                if self.page == Page::Routing {
                    self.set_page(Page::Parameters);
                } else {
                    self.draft = Some(session.board().clone());
                    self.set_page(Page::Routing);
                }
            }
            Draft(control, change) => return self.draft_route(control, change),
            Merge(earlier) => return self.move_merge(earlier),
            ApplyRoute => self.commit_route()?,
            Slots => self.slots()?,
            ReadSlot(n) => self.read_slot(n)?,
            WriteSlot(n) => self.write_slot(n, false)?,
            Back => self.set_page(self.back_page()),
            Open(i) => self.open_entry(i)?,
            Favorite => {
                if let Some(entry) = self.entry() {
                    self.shelf.toggle_favorite(entry);
                    self.refilter();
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
                                "Read only. Save a copy to keep edits.",
                                "只读会话，请保存副本以保留修改",
                            )
                            .into();
                    }
                } else {
                    store.discard()?;
                }
                self.offer_recording_recovery();
            }
            PickResponse(slot, checked) => {
                self.alter_chain([Edit::PickResponse(slot, checked)], slot)?;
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
            Insert(kind, at) if kind.needs_file() => self.pick_asset(kind, Some((at, false)))?,
            Replace(kind, slot) if kind.needs_file() => {
                self.pick_asset(kind, Some((slot, true)))?
            }
            Insert(kind, at) => self.alter_chain([Edit::Insert { at, kind }], at)?,
            Move(from, to) => self.alter_chain([Edit::Move { from, to }], from.destination(to))?,
            Duplicate(slot) => self.alter_chain(
                [Edit::Duplicate(slot)],
                Slot {
                    index: slot.index + 1,
                    ..slot
                },
            )?,
            PickReplacement(slot) => {
                if slot.pedal(session.board()).is_some() {
                    self.selected = Some(slot);
                    self.set_page(Page::Replace(slot));
                }
            }
            // Re-selecting a built-in effect should leave the edited pedal intact.
            // File-backed effects still open the asset chooser above.
            Replace(kind, slot)
                if slot
                    .pedal(session.board())
                    .is_some_and(|fx| fx.kind == kind) =>
            {
                self.selected = Some(slot);
                self.set_page(Page::Parameters);
            }
            Replace(kind, slot) => self.alter_chain([Edit::Replace { slot, kind }], slot)?,
            Remove => {
                if let Some(slot) = self.selected {
                    self.alter_chain([Edit::Remove(slot)], slot)?;
                }
            }
            Gesture(parameter, begin) => {
                if let (true, Some(slot)) = (begin, self.selected) {
                    session.begin_parameter_edit(slot, parameter);
                } else {
                    session.finish_parameter_edit();
                }
            }
            Filter(config) => {
                if let Some(slot) = self.selected {
                    session.edit(Edit::Voicing(slot, config))?;
                }
            }
            HoldPeaks => {
                self.analyzer.hold ^= true;
                self.analyzer.peaks.clear();
            }
            ListenBand => {
                if self.band < 4 && session.is_monitoring() {
                    self.analyzer.solo ^= true;
                }
            }
            Band(band) => self.band = band.min(rifflumen::dsp::peq::BANDS),
            EqPoint(slot, band, values) => {
                if Some(slot) == self.selected
                    && band < rifflumen::dsp::peq::BANDS
                    && slot
                        .pedal(session.board())
                        .is_some_and(|fx| fx.kind == Kind::Peq)
                {
                    session.edit(Edit::ParameterPair {
                        slot,
                        parameter: band * 3,
                        values,
                    })?;
                }
            }
            SetValue(parameter, value) => {
                if let Some(slot) = self.selected {
                    let edit = Edit::Parameter {
                        slot,
                        parameter,
                        change: Change::Set(value),
                    };
                    if slot
                        .pedal(session.board())
                        .is_some_and(|fx| !fx.kind.choices(parameter).is_empty())
                    {
                        self.alter_chain([edit], slot)?;
                    } else {
                        session.edit(edit)?;
                    }
                }
            }
            Blend(steps) => {
                session.edit(Edit::Global(Global::Blend, Change::Steps(steps)))?;
            }
            RestorePedal(slot) => {
                if !self.pedal_changed(slot) {
                    return Ok(());
                }
                let saved = self.saved_pedal(slot).ok_or("No saved pedal")?;
                let fx = slot.pedal(self.session.board()).ok_or("Missing effect")?;
                let mut edits = Vec::new();
                for (parameter, (&value, &original)) in fx
                    .values
                    .iter()
                    .zip(&saved.values)
                    .take(fx.kind.parameters().len())
                    .enumerate()
                {
                    if value != original {
                        edits.push(Edit::Parameter {
                            slot,
                            parameter,
                            change: Change::Set(original),
                        });
                    }
                }
                if fx.enabled != saved.enabled {
                    edits.push(Edit::Toggle(slot));
                }
                if fx.pick_response != saved.pick_response {
                    edits.push(Edit::PickResponse(slot, saved.pick_response));
                }
                if fx.voicing != saved.voicing {
                    edits.push(Edit::Voicing(slot, saved.voicing));
                }
                self.alter_chain(edits, slot)?;
            }
            Reset => {
                if let Some(slot) = self.selected {
                    let count = slot
                        .pedal(session.board())
                        .ok_or("Missing effect")?
                        .kind
                        .parameters()
                        .len();
                    let shape = slot
                        .pedal(session.board())
                        .filter(|fx| fx.kind == Kind::Peq)
                        .map(|_| Edit::Voicing(slot, Default::default()));
                    let response = slot
                        .pedal(session.board())
                        .filter(|fx| fx.pick_response)
                        .map(|_| Edit::PickResponse(slot, false));
                    self.alter_chain(
                        (0..count)
                            .map(|parameter| Edit::Parameter {
                                slot,
                                parameter,
                                change: Change::Reset,
                            })
                            .chain(shape)
                            .chain(response),
                        slot,
                    )?;
                }
            }
            Undo => self.history_step(HistoryStep::Undo)?,
            Redo => self.history_step(HistoryStep::Redo)?,
        }
        if self.matching.listening.is_some() {
            if self.match_report().is_none() {
                self.matching.clear_review();
            } else if matches!(action, Master(_) | Mute) {
                self.poll_listening()?;
            }
        }
        self.schedule_levels(matches!(
            action,
            SetValue(..) | EqPoint(..) | Gain(..) | LockValue(..) | Compensation(..) | Blend(..)
        ));
        self.checkpoint(true)
    }
}

#[cfg(test)]
mod tests;
