//! Optional macOS GPUI client. The audio engine remains in rifflumen.
mod art;
#[cfg(feature = "profiling")]
mod profile;
mod rig;
mod view;
use view::tuner::Tuner;

use gpui::{
    prelude::*, px, size, App, Application, Bounds, Context, Entity, FocusHandle, KeyDownEvent,
    Timer, TitlebarOptions, Window, WindowBounds, WindowOptions,
};
use rifflumen::{i18n::Language, library, session::Levels, Result};
use rig::{Action, Jam, LoopCommand, MidiCommand, Page, Rig};
use std::{
    path::PathBuf,
    time::{Duration, Instant},
};

#[derive(Default)]
struct Meters {
    peaks: [f32; 3],
    last: Option<Instant>,
    reduction: f32,
    limiting: bool,
}
impl Meters {
    fn display(&self) -> ([f32; 3], f32, bool, bool) {
        // level_meter displays the same empty bar below −60 dBFS. Continue
        // tracking the decay and time even when the visual state is unchanged.
        let bars = self.peaks.map(|p| if p < 0.001 { 0. } else { p });
        (bars, self.reduction, self.limiting, self.last.is_some())
    }

    fn update(&mut self, levels: Option<Levels>) -> bool {
        let before = self.display();
        if let Some(levels) = levels {
            let now = Instant::now();
            let decay = self
                .last
                .replace(now)
                .map_or(0., |last| (-3.5 * (now - last).as_secs_f32()).exp());
            for (peak, current) in self.peaks.iter_mut().zip(levels.peaks()) {
                *peak = current.max(*peak * decay);
            }
            self.reduction = levels.reduction_db;
            self.limiting = levels.limiting;
        } else {
            *self = Self::default();
        }
        self.display() != before
    }
}

struct Studio {
    rig: Rig,
    focus: FocusHandle,
    panels: view::Panels,
    meters: Entity<Meters>,
    tuner: Entity<Tuner>,
    diagnostics: Entity<view::diagnostics::Stats>,
    practice: view::practice::Practice,
    search: view::library::Search,
    bank: view::bank::Bank,
    songs: gpui::UniformListScrollHandle,
    help: bool,
    master_hovered: bool,
    master_dragging: bool,
    polling: bool,
    midi_polling: bool,
    device_picker: Option<view::devices::DevicePicker>,
    overlays: view::overlays::Overlays,
}

impl Studio {
    fn new(rig: Rig, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus = cx.focus_handle();
        focus.focus(window);
        cx.on_app_quit(|this, _| {
            this.shutdown();
            async {}
        })
        .detach();
        cx.on_release(|this, _| this.shutdown()).detach();
        let mut studio = Self {
            focus,
            rig,
            panels: view::Panels::new(cx),
            meters: cx.new(|_| Meters::default()),
            tuner: cx.new(|_| Tuner::default()),
            diagnostics: cx.new(|_| Default::default()),
            practice: view::practice::Practice::new(cx),
            search: Default::default(),
            bank: Default::default(),
            songs: Default::default(),
            help: false,
            master_hovered: false,
            master_dragging: false,
            polling: false,
            midi_polling: false,
            device_picker: None,
            overlays: Default::default(),
        };
        // Populate child views even when the initial session is already idle.
        studio.sync(cx);
        studio
    }
    fn shutdown(&mut self) {
        if let Err(e) = self.rig.finish() {
            eprintln!("RiffLumen: {e}");
        }
    }
    fn report(&mut self, err: &(dyn std::error::Error + 'static), cx: &mut Context<Self>) {
        self.rig.message = self.rig.language.describe(err);
        self.show_feedback(true, cx);
        cx.notify();
    }
    fn apply(&mut self, action: Action, cx: &mut Context<Self>) {
        self.overlays.close_menus();
        if matches!(action, Action::Help) {
            if self.rig.loading() || self.rig.audition.is_some() {
                return;
            }
            self.help = !self.help;
            cx.notify();
            return;
        }
        if matches!(
            action,
            Action::Category(..) | Action::Browse(..) | Action::Packs(_)
        ) {
            self.search.top();
        }
        if let Action::PickReplacement(slot) = action {
            if let Some(fx) = slot.pedal(self.rig.session.board()) {
                self.bank = view::bank::Bank::for_kind(fx.kind);
            }
        } else if matches!(action, Action::Add(_)) {
            self.bank = Default::default();
        }
        match self.rig.act(action) {
            Ok(())
                if matches!(action, Action::PracticeCommand(Jam::Tap))
                    && self.rig.page == Page::Practice =>
            {
                self.flash_tap(cx)
            }
            Ok(()) => self.show_feedback(false, cx),
            Err(e) => self.report(e.as_ref(), cx),
        }
        if matches!(action, Action::Preview(rig::PreviewCommand::Step(_))) {
            if let Some(i) = self.rig.preview_index() {
                self.search.reveal(i);
            }
        }
        self.follow_song();
        self.sync(cx);
    }
    fn sync(&mut self, cx: &mut Context<Self>) {
        // MIDI remains usable while monitoring is off. Idle polls read only
        // the queue, independently of the slower meter and persistence clock.
        if !self.midi_polling && self.rig.midi.connected().is_some() {
            self.midi_polling = true;
            cx.spawn(async move |this, cx| loop {
                Timer::after(Duration::from_millis(12)).await;
                let Ok(true) = this.update(cx, |studio, cx| studio.poll_midi(cx)) else {
                    break;
                };
            })
            .detach();
        }
        self.rig.poll_analyzer();
        self.refresh_practice(cx);
        self.refresh_stats(cx);
        if self.rig.page == Page::Tuner {
            self.refresh_tuner(cx);
        }
        if !self.rig.session.has_audio_output() {
            self.meters.update(cx, |m, cx| {
                if m.update(None) {
                    cx.notify();
                }
            });
        }
        if !self.polling && (self.rig.session.has_audio_output() || self.rig.pending()) {
            self.polling = true;
            cx.spawn(async move |this, cx| {
                let mut delay = 33;
                loop {
                    Timer::after(Duration::from_millis(delay)).await;
                    let Ok(Some(next)) = this.update(cx, |studio, cx| studio.poll(cx)) else {
                        break;
                    };
                    delay = next;
                }
            })
            .detach();
        }
        cx.notify();
    }
    fn poll_midi(&mut self, cx: &mut Context<Self>) -> bool {
        if self.rig.midi.connected().is_none() {
            self.midi_polling = false;
            return false;
        }
        let paused = self.help
            || self.device_picker.is_some()
            || self.search.editing()
            || self.overlays.block_midi();
        match self.rig.poll_midi(paused) {
            Ok(true) => {
                self.follow_song();
                self.sync(cx);
            }
            Err(e) => self.report(e.as_ref(), cx),
            Ok(false) => {}
        }
        true
    }
    fn poll(&mut self, cx: &mut Context<Self>) -> Option<u64> {
        let switching = self.rig.session.input().pending() || self.rig.session.output().pending();
        let monitor_status = self.rig.poll_devices();
        if self.rig.audition.is_some() && !self.rig.session.is_monitoring() {
            if let Err(e) = self.rig.act(Action::EndAudition(false)) {
                self.report(e.as_ref(), cx);
            }
            cx.notify();
        }
        if matches!(monitor_status, Ok(true)) {
            self.show_feedback(false, cx);
            cx.notify();
        }
        if let Err(e) = monitor_status {
            self.report(e.as_ref(), cx);
        }
        if self.rig.poll_ladder() {
            cx.notify();
        }
        if self.rig.poll_analyzer() {
            cx.notify();
        }
        if self.rig.poll_cabinet() {
            cx.notify();
        }
        let preparing = self.rig.loading();
        match self.rig.poll_library() {
            Ok(true) => {
                if preparing && !self.rig.loading() {
                    self.follow_song();
                    self.show_feedback(false, cx);
                }
                cx.notify();
            }
            Ok(false) => {}
            Err(e) => self.report(e.as_ref(), cx),
        }
        match self.rig.session.poll_track() {
            Ok(true) => {
                self.audio_loaded(cx);
                self.rig.schedule_levels(false);
                self.rig.calibration = rig::Calibration::Idle;
                if let Some(path) = self.rig.session.transport().path() {
                    let home = self.rig.practice_home();
                    if path.starts_with(home.join("tracks")) || path.starts_with(home.join("takes"))
                    {
                        self.rig
                            .shelf
                            .visit(library::Entry::File(path.to_path_buf()));
                        self.rig.refilter();
                        if let Err(e) = self.rig.checkpoint(true) {
                            self.report(e.as_ref(), cx);
                        }
                    }
                }
                cx.notify();
            }
            Err(e) => self.report(e.as_ref(), cx),
            Ok(false) => {}
        }
        match self.rig.poll_levels(Instant::now()) {
            Ok(true) => cx.notify(),
            Ok(false) => {}
            Err(e) => self.report(e.as_ref(), cx),
        }
        self.refresh_practice(cx);
        if switching {
            cx.notify();
        }
        if let Err(e) = self.rig.checkpoint(false) {
            self.report(e.as_ref(), cx);
        }
        let output_active = self.rig.session.has_audio_output();
        if self.rig.poll_calibration() {
            cx.notify();
        }
        self.refresh_stats(cx);
        if output_active || self.meters.read(cx).last.is_some() {
            let levels = self.rig.session.take_levels();
            if self.rig.observe_setup(levels) {
                cx.notify();
            }
            self.meters.update(cx, |m, cx| {
                if m.update(levels) {
                    cx.notify();
                }
            });
        }
        if self.rig.page == Page::Tuner {
            self.refresh_tuner(cx);
        }
        if output_active || self.rig.analyzing_cab() || self.rig.preview.playing() {
            Some(33)
        } else if self.rig.pending() {
            Some(125)
        } else {
            self.polling = false;
            None
        }
    }

    fn keys(&mut self, e: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        use Action::*;
        let k = &e.keystroke;
        if k.modifiers.platform && matches!(k.key.as_str(), "q" | "w") {
            window.remove_window();
            return;
        }
        if self.rig.needs_recovery() {
            if k.key == "f6" && !e.is_held {
                self.apply(Language, cx);
            }
            return;
        }
        if self.help {
            if matches!(k.key.as_str(), "escape" | "f1" | "?" | "/") {
                self.apply(Help, cx);
            }
            return;
        }
        if self.rig.audition.is_some() {
            match k.key.as_str() {
                "left" | "right" if !e.is_held => self.apply(StepModel(k.key == "right"), cx),
                "escape" => self.apply(EndAudition(false), cx),
                "enter" if !e.is_held => self.apply(EndAudition(true), cx),
                "m" if !e.is_held => self.apply(Mute, cx),
                "space" if !e.is_held => self.apply(Listen, cx),
                "-" => self.apply(Master(-1), cx),
                "=" | "+" => self.apply(Master(1), cx),
                _ => {}
            }
            return;
        }
        if self.device_keys(e, cx)
            || self.search_keys(e, window, cx)
            || self.overlay_keys(e, window, cx)
        {
            return;
        }
        if !e.is_held
            && self.rig.page == Page::Live
            && k.key == "f"
            && !k.modifiers.platform
            && !k.modifiers.control
        {
            window.toggle_fullscreen();
            return;
        }
        let repeat_seek = self.rig.page == Page::Practice
            && !k.modifiers.platform
            && !k.modifiers.control
            && matches!(k.key.as_str(), "left" | "right");
        if e.is_held && !repeat_seek && !matches!(k.key.as_str(), "-" | "=" | "+") {
            return;
        }
        if !k.modifiers.platform && !k.modifiers.control {
            if self.rig.preview.entry.is_some() {
                use rig::PreviewCommand as P;
                let cmd = match k.key.as_str() {
                    "left" => Some(P::Step(false)),
                    "right" => Some(P::Step(true)),
                    "escape" => Some(P::Close),
                    "tab" => Some(P::Switch),
                    _ => None,
                };
                if let Some(cmd) = cmd {
                    self.apply(Preview(cmd), cx);
                    return;
                }
            }
            if self.rig.page == Page::Tuner && self.tuner_key(&k.key, cx) {
                return;
            }
            if self.rig.page == Page::Looper {
                match k.key.as_str() {
                    "delete" | "backspace" => {
                        self.clear_loop(window, cx);
                        return;
                    }
                    "k" | "h" => {
                        self.apply(
                            PracticeCommand(if k.key == "k" { Jam::Click } else { Jam::Tap }),
                            cx,
                        );
                        return;
                    }
                    key => {
                        if let Some(cmd) = LoopCommand::key(key) {
                            self.apply(Loop(cmd), cx);
                            return;
                        }
                    }
                }
            }
            if self.rig.page == Page::Midi
                && (k.key == "z" || (k.key == "escape" && self.rig.midi.controller.learn.is_some()))
            {
                self.apply(Midi(MidiCommand::Learn), cx);
                return;
            }
        }
        if !k.modifiers.platform && !k.modifiers.control && self.rig.page == Page::Practice {
            if let Some(cmd) = Jam::key(k.key.as_str()) {
                self.apply(PracticeCommand(cmd), cx);
                return;
            }
        }
        if !k.modifiers.platform
            && !k.modifiers.control
            && self.stage_key(k.key.as_str(), window, cx)
        {
            return;
        }
        if matches!(self.rig.page, Page::Add(_) | Page::Replace(_))
            && !k.modifiers.platform
            && !k.modifiers.control
            && matches!(k.key.as_str(), "left" | "right")
        {
            self.bank.step(k.key == "right");
            cx.notify();
            return;
        }
        let action = match k.key.as_str() {
            "p" if k.modifiers.platform => Slots,
            "f" if k.modifiers.platform => {
                self.start_search(window, cx);
                return;
            }
            "z" if k.modifiers.platform && k.modifiers.shift => Redo,
            "z" if k.modifiers.platform => Undo,
            "s" if k.modifiers.platform && k.modifiers.shift => {
                self.open_prompt(view::overlays::Form::SaveAs, window, cx);
                return;
            }
            "s" if k.modifiers.platform => Save,
            "d" if k.modifiers.platform && self.rig.page == Page::Parameters => {
                match self.rig.selected {
                    Some(slot) => Duplicate(slot),
                    None => return,
                }
            }
            _ if k.modifiers.platform || k.modifiers.control => return,
            "f1" | "?" => Help,
            "/" if k.modifiers.shift => Help,
            "w" => Routing,
            "j" => Practice,
            "u" => Loop(LoopCommand::Panel),
            "z" | "f5" => Midi(MidiCommand::Panel),
            "r" => PracticeCommand(Jam::Record),
            "l" if !self.rig.needs_recovery() => {
                self.choose_track(cx);
                return;
            }
            "space" => Listen,
            "b" => Bypass,
            "m" => Mute,
            "t" => Tuner,
            "f4" => StudioSettings,
            "h" | "f9" => Diagnostics,
            "g" if self.rig.page == Page::Diagnostics => Calibrate,
            "f6" => Language,
            "escape" => Back,
            "-" => Master(-1),
            "=" | "+" => Master(1),
            "enter" if self.rig.page == Page::Parameters => match self.rig.selected {
                Some(s) => Toggle(s),
                None => return,
            },
            "backspace" | "delete" if self.rig.page == Page::Parameters => Remove,
            _ => return,
        };
        self.apply(action, cx);
    }
}

fn options() -> Result<(PathBuf, Option<Language>, Option<usize>)> {
    let mut args = std::env::args().skip(1);
    let (mut home, mut lang, mut preset) = (library::home(), None, None);
    while let Some(arg) = args.next() {
        let mut value = || args.next().ok_or("Missing option value");
        match arg.as_str() {
            "--lang" => lang = Some(Language::parse(&value()?)?),
            "--zh" => lang = Some(Language::Chinese),
            "--home" => home = value()?.into(),
            "--factory" => {
                preset = Some(
                    value()?
                        .parse::<usize>()?
                        .checked_sub(1)
                        .filter(|n| *n < rifflumen::preset::FACTORY.len())
                        .ok_or("Choose factory 1-10")?,
                )
            }
            _ => return Err(format!("Unknown option {arg}").into()),
        }
    }
    Ok((home, lang, preset))
}

fn open_studio(cx: &mut App, rig: Rig, show: bool) -> gpui::WindowHandle<Studio> {
    cx.on_window_closed(|cx| {
        if cx.windows().is_empty() {
            cx.quit()
        }
    })
    .detach();
    let bounds = Bounds::centered(None, size(px(1240.), px(798.)), cx);
    cx.open_window(
        WindowOptions {
            show,
            focus: show,
            titlebar: Some(TitlebarOptions {
                title: Some("RiffLumen".into()),
                appears_transparent: true,
                traffic_light_position: Some(view::traffic_light_position()),
            }),
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            window_min_size: Some(size(px(1000.), px(680.))),
            ..Default::default()
        },
        move |window, cx| cx.new(|cx| Studio::new(rig, window, cx)),
    )
    .expect("Open RiffLumen window")
}

fn main() -> Result<()> {
    #[cfg(feature = "profiling")]
    if std::env::args().nth(1).as_deref() == Some("--profile") {
        return profile::run();
    }
    let (home, lang, preset) = options()?;
    let app = Application::new().with_assets(rifflumen_ui::BrandAssets);
    app.run(move |cx: &mut App| {
        open_studio(cx, Rig::open(home, lang, preset), true);
        cx.activate(true);
    });
    Ok(())
}

#[test]
fn meters_keep_pre_and_post_limiter_peaks_separate() {
    let mut meters = Meters::default();
    meters.update(Some(Levels {
        input: 0.5,
        output: 2.,
        protected: 0.8912509,
        reduction_db: 7.0206,
        limiting: true,
    }));
    assert_eq!(meters.peaks, [0.5, 2., 0.8912509]);
    assert_eq!(meters.reduction, 7.0206);
    assert!(meters.limiting);
    meters.update(None);
    assert_eq!(meters.peaks, [0.; 3]);
    assert!(!meters.limiting);
}

#[test]
fn silent_meters_keep_polling_without_requesting_identical_frames() {
    let mut meters = Meters::default();
    let mut levels = Levels {
        input: 0.,
        output: 0.,
        protected: 0.,
        reduction_db: 0.,
        limiting: false,
    };
    assert!(meters.update(Some(levels))); // monitor went live
    assert!(!meters.update(Some(levels)));
    levels.input = 0.0009;
    assert!(!meters.update(Some(levels)));
    levels.input = 0.25;
    assert!(meters.update(Some(levels)));
    levels.input = 0.;
    meters.last = Some(Instant::now() - Duration::from_secs(3));
    assert!(meters.update(Some(levels))); // draw the final empty bar
    assert!(!meters.update(Some(levels)));
    levels.limiting = true;
    assert!(meters.update(Some(levels)));
    levels.reduction_db = 1.;
    assert!(meters.update(Some(levels)));
    assert!(meters.update(None));
    assert!(!meters.update(None));
}
