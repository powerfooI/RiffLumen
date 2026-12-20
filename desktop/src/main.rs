//! Optional macOS GPUI client. The audio engine remains in rifflumen.
mod art;
mod rig;
mod view;

use gpui::{
    prelude::*, px, size, App, Application, Bounds, Context, Entity, FocusHandle, KeyDownEvent,
    Timer, Window, WindowBounds, WindowOptions,
};
use rifflumen::{i18n::Language, library, practice::Note, session::Levels, Result};
use rig::{Action, Page, Rig};
use std::{path::PathBuf, time::Duration};

#[derive(Default)]
struct Meters {
    input: f32,
    output: f32,
    limiting: bool,
}
impl Meters {
    fn update(&mut self, levels: Option<Levels>) {
        if let Some(levels) = levels {
            self.input = levels.input.max(self.input * 0.86);
            self.output = levels.protected.max(self.output * 0.86);
            self.limiting = levels.limiting;
        } else {
            *self = Self::default();
        }
    }
}

#[derive(Default)]
struct Tuner {
    note: Option<Note>,
    live: bool,
    lang: Language,
}

struct Studio {
    rig: Rig,
    focus: FocusHandle,
    meters: Entity<Meters>,
    tuner: Entity<Tuner>,
    polling: bool,
    routing: Option<bool>,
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
        Self {
            focus,
            rig,
            meters: cx.new(|_| Meters::default()),
            tuner: cx.new(|_| Tuner::default()),
            polling: false,
            routing: None,
            overlays: Default::default(),
        }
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
    fn refresh_tuner(&mut self, cx: &mut Context<Self>) {
        let note = self.rig.session.tuner_note();
        self.tuner.update(cx, |t, cx| {
            t.note = note;
            t.live = self.rig.session.is_monitoring();
            t.lang = self.rig.language;
            cx.notify();
        });
    }
    fn apply(&mut self, action: Action, cx: &mut Context<Self>) {
        self.overlays.close_menus();
        match self.rig.act(action) {
            Ok(()) => self.show_feedback(false, cx),
            Err(e) => self.report(e.as_ref(), cx),
        }
        self.sync(cx);
    }
    fn sync(&mut self, cx: &mut Context<Self>) {
        if self.rig.page == Page::Tuner {
            self.refresh_tuner(cx);
        }
        if !self.rig.session.is_monitoring() {
            self.meters.update(cx, |m, cx| {
                m.update(None);
                cx.notify();
            });
        }
        if !self.polling && (self.rig.session.is_monitoring() || self.rig.pending()) {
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
    fn poll(&mut self, cx: &mut Context<Self>) -> Option<u64> {
        let switching = self.rig.session.input().pending() || self.rig.session.output().pending();
        if let Err(e) = self.rig.session.poll() {
            self.report(e.as_ref(), cx);
        }
        if switching {
            cx.notify();
        }
        if let Err(e) = self.rig.checkpoint(false) {
            self.report(e.as_ref(), cx);
        }
        let live = self.rig.session.is_monitoring();
        if live || self.meters.read(cx).input > 0. || self.meters.read(cx).output > 0. {
            let levels = self.rig.session.take_levels();
            self.meters.update(cx, |m, cx| {
                m.update(levels);
                cx.notify();
            });
        }
        if self.rig.page == Page::Tuner {
            self.refresh_tuner(cx);
        }
        if live {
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
        if self.overlay_keys(e, window, cx) {
            return;
        }
        if self.routing.is_some() {
            if k.key == "escape" {
                self.routing = None;
                cx.notify();
            }
            return;
        }
        if e.is_held && !matches!(k.key.as_str(), "-" | "=" | "+") {
            return;
        }
        let action = match k.key.as_str() {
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
            "space" => Listen,
            "b" => Bypass,
            "m" => Mute,
            "t" => Tuner,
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

fn main() -> Result<()> {
    let (home, lang, preset) = options()?;
    Application::new().run(move |cx: &mut App| {
        cx.on_window_closed(|cx| {
            if cx.windows().is_empty() {
                cx.quit()
            }
        })
        .detach();
        let bounds = Bounds::centered(None, size(px(1240.), px(798.)), cx);
        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                window_min_size: Some(size(px(1000.), px(680.))),
                ..Default::default()
            },
            move |window, cx| {
                window.set_window_title("RiffLumen");
                let rig = Rig::open(home, lang, preset);
                cx.new(|cx| Studio::new(rig, window, cx))
            },
        )
        .expect("Open RiffLumen window");
        cx.activate(true);
    });
    Ok(())
}
