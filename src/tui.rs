//! Terminal lifecycle, shared panel state and event loop.
mod browser;
mod chain;
mod chain_keys;
mod compare;
mod dial;
mod display;
mod input;
mod looper;
mod midi;
mod playback;
mod recovery;
mod scenes;
mod stage;
mod view;

mod workbench;
use super::{Language, Settings};
use crate::terminal_text::TerminalText;
use crossterm::{
    cursor::{Hide, Show},
    event::{
        self, DisableMouseCapture, EnableMouseCapture, Event, KeyCode, KeyEvent, KeyEventKind,
        KeyModifiers, MouseButton, MouseEventKind,
    },
    execute,
    style::ResetColor,
    terminal::{self, Clear, ClearType, EnterAlternateScreen, LeaveAlternateScreen},
};
use ratatui_core::layout::Rect;
use ratatui_crossterm::CrosstermBackend;
use rifflumen::Result;
use rifflumen::{
    editor::{Edit, Feedback, Slot},
    library::{self, Category},
    practice::Note,
    preset::{factory, Kind, Preset, FACTORY},
    session::{is_stomp, Levels, Session},
};
use std::{
    io::{self, IsTerminal},
    time::{Duration, Instant},
};
use workbench::{Page, Tools};

struct Restore;
impl Drop for Restore {
    fn drop(&mut self) {
        let _ = execute!(
            io::stdout(),
            DisableMouseCapture,
            ResetColor,
            Show,
            LeaveAlternateScreen
        );
        let _ = terminal::disable_raw_mode();
    }
}

#[derive(Clone, Copy)]
enum Hit {
    Key(KeyCode),
    Knob(usize),
    Switch(usize),
    Lane(usize),
    Pedal(Slot),
    Bank(Kind),
    Edge(usize, usize),
    Parameter(usize),
    Row(usize),
    Category(usize),
    Collection(usize),
    Favorite(usize),
    Timeline,
}

#[derive(Default)]
struct Meter {
    level: f32,
    clip_until: Option<Instant>,
}
impl Meter {
    fn tick(&mut self, peak: f32, now: Instant, decay: f32) {
        self.level = peak.max(self.level * decay);
        if peak >= 1. {
            self.clip_until = Some(now + Duration::from_millis(900));
        } else if self.clip_until.is_some_and(|t| now >= t) {
            self.clip_until = None;
        }
    }
}

struct Deck {
    knob: usize,
    compact: bool,
    mono: bool,
    help: bool,
    hits: Vec<(Rect, Hit)>,
    meters: [Meter; 3],
    reduction_db: f32,
    limiting: bool,
    recovering: bool,
    last: Instant,
}

impl Deck {
    fn new() -> Self {
        Self {
            knob: 0,
            compact: false,
            mono: std::env::var_os("NO_COLOR").is_some_and(|v| !v.is_empty()),
            help: false,
            hits: vec![],
            meters: Default::default(),
            reduction_db: 0.,
            limiting: false,
            recovering: false,
            last: Instant::now(),
        }
    }

    fn tick(&mut self, peaks: Option<Levels>) -> bool {
        let levels = |meters: &[Meter; 3]| {
            meters.each_ref().map(|m| {
                (
                    if m.level < 0.00001 { 0. } else { m.level },
                    m.clip_until.is_some(),
                )
            })
        };
        let before = (levels(&self.meters), self.limiting);
        let now = Instant::now();
        let decay = (-3.5 * (now - self.last).as_secs_f32()).exp();
        self.last = now;
        if let Some(peaks) = peaks {
            let values = [peaks.input, peaks.output, peaks.protected];
            for (meter, value) in self.meters.iter_mut().zip(values) {
                meter.tick(value, now, decay);
            }
            self.reduction_db = peaks.reduction_db;
            self.limiting = peaks.limiting;
        } else {
            self.limiting = false;
            self.reduction_db = 0.;
            self.meters = Default::default();
        }
        before != (levels(&self.meters), self.limiting)
    }
}

struct Panel {
    lang: Language,
    session: Session,
    deck: Deck,
    tools: Tools,
    message: String,
}

impl Panel {
    fn toggle(&mut self) -> Result<()> {
        if self.session.is_monitoring() {
            if self.tools.page == Page::Calibrate {
                self.tools.back();
            }
            return self.session.stop();
        }
        self.session.start()
    }
    fn edit(&mut self, edit: Edit) -> Result<()> {
        let feedback = self.session.edit(edit)?;
        self.after_edit(feedback);
        Ok(())
    }

    fn after_edit(&mut self, feedback: Feedback) {
        match feedback {
            Feedback::None | Feedback::Unchanged => {}
            Feedback::Bound(number) => self.message = self.lang.bound_cc(number),
            Feedback::Expression([heel, toe]) => self.message = self.lang.expression(heel, toe),
            Feedback::Loaded { kind, trim, info } => {
                self.message = self.lang.loaded(kind.name(), trim);
                if let Some(ir) = info.filter(|ir| ir.period < ir.taps) {
                    self.message
                        .push_str(&self.lang.repeated_ir(ir.taps / ir.period, ir.period));
                }
            }
        }
        if self.tools.page == Page::Calibrate {
            self.tools.back();
        }
    }

    fn recall(&mut self, next: Preset) -> Result<()> {
        self.session.recall(next)?;
        self.after_recall();
        Ok(())
    }

    fn after_recall(&mut self) {
        if self.tools.page == Page::Calibrate {
            self.tools.back();
        }
        self.tools.reset_cursor();
    }
}
pub fn run(settings: Settings, board: Preset, lang: Language) -> Result<()> {
    if !io::stdin().is_terminal() || !io::stdout().is_terminal() {
        return Err(lang.need_terminal().into());
    }
    let session = Session::discover(board, settings.format(), settings.gain_db)?;
    terminal::enable_raw_mode()?;
    let _guard = Restore;
    execute!(
        io::stdout(),
        EnterAlternateScreen,
        EnableMouseCapture,
        Hide,
        Clear(ClearType::All)
    )?;
    let mut backend = CrosstermBackend::new(io::stdout());
    let mut display = display::Display::default();
    let mut p = Panel {
        lang,
        session,
        deck: Deck::new(),
        tools: Tools::default(),
        message: String::new(),
    };
    let mut store = p.open_store(&settings);
    // Resolve a crash copy before accepting transport, MIDI or editor actions.
    while p.deck.recovering {
        display.refresh(&mut backend, &mut p, &settings, true, false)?;
        let Event::Key(key) = event::read()? else {
            continue;
        };
        if key.kind != KeyEventKind::Press {
            continue;
        }
        p.message.clear();
        let action = match key.code {
            KeyCode::Char('q' | 'Q') => return Ok(()),
            KeyCode::Char('c') if key.modifiers.contains(KeyModifiers::CONTROL) => return Ok(()),
            KeyCode::Char('r' | 'R') => p.recover(&mut store),
            KeyCode::Char('d' | 'D') => store.discard(),
            KeyCode::F(6) => {
                p.lang.toggle();
                continue;
            }
            _ => continue,
        };
        match action {
            Ok(()) => p.deck.recovering = false,
            Err(e) => {
                p.message = p
                    .lang
                    .resume_error(crate::terminal_text::describe(p.lang, e.as_ref()))
            }
        }
    }
    let mut midi = settings
        .midi
        .map(rifflumen::midi::Input::connect)
        .transpose()?;
    if let Some(path) = &settings.track {
        p.load_track(path.clone(), false)?;
    }
    let mut dirty = true;
    'refresh: loop {
        dirty |= p.session.comparison().pending()
            || p.session.input().pending()
            || p.session.output().pending();
        let decoding = p.session.transport().decoding();
        if let Err(e) = p.session.poll_track() {
            p.message = crate::terminal_text::describe(p.lang, e.as_ref());
        }
        dirty |= decoding != p.session.transport().decoding();
        if let Some(input) = &mut midi {
            if let Some(first) = input.poll() {
                dirty = true;
                let messages = std::iter::once(first)
                    .chain(std::iter::from_fn(|| input.poll()))
                    .take(512);
                if let Err(e) = p.midi_events(messages, &settings) {
                    p.message = crate::terminal_text::describe(p.lang, e.as_ref());
                }
            }
        }
        if let Err(e) = p.session.poll() {
            dirty = true;
            if p.tools.page == Page::Calibrate {
                p.tools.back();
            }
            p.message = crate::terminal_text::describe(p.lang, e.as_ref());
        }
        p.tools.note = p.session.tuner_note();
        if let Err(e) = p.poll_match() {
            dirty = true;
            p.message = crate::terminal_text::describe(p.lang, e.as_ref());
        }
        if store.poll(p.snapshot(), dirty, Instant::now()).is_err() {
            p.message = p.lang.recovery_failed().into();
            dirty = true;
        }
        let levels_changed = p.deck.tick(p.session.take_levels());
        display.refresh(&mut backend, &mut p, &settings, dirty, levels_changed)?;
        dirty = false;
        let deadline = Instant::now() + Duration::from_millis(if midi.is_some() { 16 } else { 50 });
        let action = loop {
            if (p.session.is_monitoring()
                || midi.is_some()
                || store.pending()
                || p.session.transport().decoding()
                || p.session.comparison().pending())
                && (Instant::now() >= deadline
                    || !event::poll(deadline.saturating_duration_since(Instant::now()))?)
            {
                continue 'refresh;
            }
            let e = event::read()?;
            if matches!(e, Event::Resize(_, _)) {
                dirty = true;
                p.tools.chain.drag = None;
                continue 'refresh;
            }
            if let Some(result) = p.input(e, &settings) {
                dirty = true;
                break result;
            }
        };
        match action {
            Ok(true) => break,
            Ok(false) => {}
            Err(e) => p.message = crate::terminal_text::describe(p.lang, e.as_ref()),
        }
    }
    let stopped = p.session.stop();
    store
        .finish(p.snapshot())
        .map_err(|e| p.lang.home_readonly(e))?;
    stopped
}

fn cycle(i: usize, n: usize, forward: bool) -> usize {
    if forward {
        (i + 1) % n
    } else {
        (i + n - 1) % n
    }
}

#[cfg(test)]
mod tests;
