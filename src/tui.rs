mod chain;
mod compare;
mod dial;
mod display;
mod looper;
mod recovery;
mod scenes;
mod stage;
mod state;
mod view;

mod workbench;
use super::{Language, Settings};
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
    audio::Monitor,
    editor::Slot,
    library::{self, Category},
    practice::{Mix, Note, Track},
    preset::{factory, Kind, Preset, FACTORY},
    session::{default_channel, is_stomp, Session},
};
use std::{
    io::{self, IsTerminal},
    sync::atomic::Ordering::Relaxed,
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

    fn tick(&mut self, monitor: Option<&Monitor>) -> bool {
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
        if let Some(m) = monitor {
            let c = m.controls();
            for (meter, value) in self.meters.iter_mut().zip([&c.input, &c.output]) {
                meter.tick(f32::from_bits(value.swap(0, Relaxed)), now, decay);
            }
            let (peak, db, limiting) = c.take_limiter(m.rate());
            self.meters[2].tick(peak, now, decay);
            self.reduction_db = db;
            self.limiting = limiting;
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
    fn input(&mut self, e: Event, s: &Settings) -> Option<Result<bool>> {
        if let Event::Mouse(m) = e {
            if m.kind == MouseEventKind::Moved {
                return None;
            }
            if self.tools.page == Page::Chain && !self.deck.help {
                if matches!(m.kind, MouseEventKind::Down(_)) {
                    self.tools.learn = None;
                    self.message.clear();
                }
                if let Some(result) = self.chain_mouse(m, s) {
                    return Some(result.map(|()| false));
                }
                if self.tools.chain.drag.is_some() {
                    return None;
                }
            }
        }
        let key = self.event(e)?;
        if self.tools.chain.drag.take().is_some() && key.code == KeyCode::Esc {
            return Some(Ok(false));
        }
        Some(self.dispatch(key, s))
    }

    fn event(&mut self, e: Event) -> Option<KeyEvent> {
        let t = &mut self.tools;
        match e {
            Event::Key(k) if k.kind != KeyEventKind::Release => Some(k),
            Event::Mouse(m) => {
                let (area, action) = self
                    .deck
                    .hits
                    .iter()
                    .rev()
                    .find(|(rect, _)| rect.contains((m.column, m.row).into()))?;
                match (*action, m.kind) {
                    (Hit::Timeline, MouseEventKind::Down(MouseButton::Left)) => {
                        let progress = f32::from(m.column - area.x) / f32::from(area.width);
                        self.session
                            .monitor
                            .as_ref()?
                            .practice
                            .seek(progress * t.duration);
                        Some(KeyCode::Null.into())
                    }
                    // B on the keyboard marks a region in Practice. The header
                    // badge still controls global bypass.
                    (Hit::Key(KeyCode::Char('b')), MouseEventKind::Down(MouseButton::Left))
                        if t.page == Page::Jam =>
                    {
                        self.session.bypass = false;
                        Some(KeyCode::Null.into())
                    }
                    (Hit::Key(code), MouseEventKind::Down(MouseButton::Left)) => Some(code.into()),
                    (Hit::Lane(i), MouseEventKind::Down(MouseButton::Left)) => {
                        t.select(i, 0);
                        Some(KeyCode::Null.into())
                    }
                    (Hit::Collection(i), MouseEventKind::Down(MouseButton::Left)) => {
                        t.shelf.filter = i;
                        t.index = 0;
                        t.refilter();
                        Some(KeyCode::Null.into())
                    }
                    (Hit::Favorite(i), MouseEventKind::Down(MouseButton::Left)) => {
                        t.index = i;
                        Some(KeyCode::Char('*').into())
                    }
                    (Hit::Category(i), MouseEventKind::Down(MouseButton::Left)) => {
                        t.change_category(i);
                        Some(KeyCode::Char('u').into())
                    }
                    (Hit::Parameter(i), kind) => {
                        let key = match kind {
                            MouseEventKind::ScrollUp => KeyCode::Right,
                            MouseEventKind::ScrollDown => KeyCode::Left,
                            MouseEventKind::Down(MouseButton::Left) => KeyCode::Null,
                            _ => return None,
                        };
                        t.param = i;
                        Some(key.into())
                    }
                    (Hit::Row(i), MouseEventKind::Down(MouseButton::Left)) => {
                        let activate = match t.page {
                            Page::Routing => {
                                t.route_cursor = i;
                                false
                            }
                            Page::Setlist => {
                                t.song = i;
                                true
                            }
                            Page::Library | Page::Add => {
                                t.index = i;
                                true
                            }
                            Page::Jam => {
                                t.jam = i;
                                false
                            }
                            _ => return None,
                        };
                        Some(
                            if activate {
                                KeyCode::Enter
                            } else {
                                KeyCode::Null
                            }
                            .into(),
                        )
                    }
                    (Hit::Row(_), MouseEventKind::ScrollUp) => Some(KeyCode::Up.into()),
                    (Hit::Row(_), MouseEventKind::ScrollDown) => Some(KeyCode::Down.into()),
                    (hit @ (Hit::Knob(i) | Hit::Switch(i)), kind) => {
                        let code = match kind {
                            MouseEventKind::Down(MouseButton::Left)
                                if matches!(hit, Hit::Switch(_)) =>
                            {
                                KeyCode::Enter
                            }
                            MouseEventKind::Down(MouseButton::Left) => KeyCode::Null,
                            MouseEventKind::ScrollUp => KeyCode::Char(']'),
                            MouseEventKind::ScrollDown => KeyCode::Char('['),
                            _ => return None,
                        };
                        self.deck.knob = i;
                        Some(code.into())
                    }
                    _ => None,
                }
            }
            _ => None,
        }
    }

    fn toggle(&mut self) -> Result<()> {
        if self.session.monitor.is_some() {
            if self.tools.page == Page::Calibrate {
                self.tools.back();
            }
            return self.session.stop();
        }
        self.session.start()?;
        if let (Some(track), Some(m)) = (&self.tools.audio, &mut self.session.monitor) {
            if let Err(e) = m.practice.load(track.clone()) {
                self.session.stop()?;
                return Err(e);
            }
            m.practice.region(self.tools.a, self.tools.b);
        }
        Ok(())
    }
    fn apply(&mut self, next: Preset) -> Result<()> {
        self.session.apply(next)?;
        if self.tools.page == Page::Calibrate {
            self.tools.back();
        }
        Ok(())
    }
    fn recall(&mut self, next: Preset) -> Result<()> {
        self.session.recall(next)?;
        if self.tools.page == Page::Calibrate {
            self.tools.back();
        }
        self.tools.reset_cursor();
        Ok(())
    }
    fn sync(&self) {
        self.session.sync();
        if let Some(m) = &self.session.monitor {
            m.practice.update(self.tools.mix);
            m.practice.drums(self.tools.drums);
            m.practice.looper.configure(self.tools.loop_options);
            m.practice.transpose(self.tools.key);
        }
    }
    fn dispatch(&mut self, k: KeyEvent, settings: &Settings) -> Result<bool> {
        // Handle the language key before modal text input and MIDI learn.
        if k.code == KeyCode::F(6) {
            if k.kind == KeyEventKind::Press {
                self.lang.toggle();
                self.message.clear();
                if self.tools.learn.is_some() {
                    self.message.push_str(self.lang.midi_learn());
                }
            }
            return Ok(false);
        }
        self.tools.learn = None;
        let live = self.session.monitor.is_some();
        self.message.clear();
        if k.code == KeyCode::Char('c') && k.modifiers.contains(KeyModifiers::CONTROL) {
            return Ok(true);
        }
        if !self.deck.help && self.tools.typing() && k.code != KeyCode::F(1) {
            if k.modifiers.contains(KeyModifiers::CONTROL) {
                return Ok(false);
            }
            if self.tools.page == Page::Save {
                // Holding Enter must not confirm an overwrite on key repeat.
                if k.code != KeyCode::Enter || k.kind == KeyEventKind::Press {
                    self.save_key(k.code, settings)?;
                }
                return Ok(false);
            }
            if self.tools.filter_key(k.code) {
                return Ok(false);
            }
        }
        match k.code {
            KeyCode::Esc if self.deck.help => self.deck.help = false,
            KeyCode::Char('?') | KeyCode::F(1) => self.deck.help = !self.deck.help,
            KeyCode::Char('m' | 'M') => self.session.change(3, None)?,
            _ if self.deck.help => {}
            KeyCode::Char(c @ ('z' | 'y')) if k.modifiers.contains(KeyModifiers::CONTROL) => {
                if c == 'z' {
                    self.session.undo()?;
                } else {
                    self.session.redo()?;
                }
                self.tools.reset_cursor();
                if matches!(self.tools.page, Page::Calibrate | Page::Add) {
                    self.tools.back();
                }
                let (undo, redo) = self.session.history();
                self.message = self.lang.history(undo, redo);
            }
            KeyCode::F(7) => self.swap()?,
            KeyCode::Char('v' | 'V') if matches!(self.tools.page, Page::Board | Page::Scenes) => {
                self.tools.open(Page::Scenes);
            }
            KeyCode::F(n @ 10..=12) => self.choose_scene(usize::from(n - 10))?,
            KeyCode::Char(n @ '1'..='3') if self.tools.page == Page::Scenes => {
                self.choose_scene(n as usize - '1' as usize)?
            }

            KeyCode::Char('n' | 'N') | KeyCode::F(8) => {
                self.tools.compare.enabled = !self.tools.compare.enabled
            }
            KeyCode::Char('h' | 'H') if self.tools.page != Page::Jam => {
                self.tools.open(Page::Performance)
            }
            KeyCode::F(9) => self.tools.open(Page::Performance),
            KeyCode::Char('a' | 'A') if self.tools.page == Page::Board => {
                if self.session.alternate().is_none() {
                    self.swap()?;
                }
                self.tools.open(Page::Compare);
            }
            KeyCode::Esc if self.tools.page != Page::Board => self.tools.back(),
            KeyCode::Esc | KeyCode::Char('q' | 'Q') => return Ok(true),
            KeyCode::Char(' ') if k.kind == KeyEventKind::Press => self.toggle()?,
            KeyCode::Char('+' | '=') => self.session.change(3, Some(1))?,
            KeyCode::Char('-') => self.session.change(3, Some(-1))?,
            KeyCode::Char('b' | 'B') if self.tools.page != Page::Jam => {
                self.session.bypass = !self.session.bypass;
                if self.tools.page == Page::Calibrate {
                    self.tools.back();
                }
            }
            KeyCode::Char('g' | 'G') => {
                if self.session.bypass {
                    return Err(self.lang.turn_off_bypass().into());
                }
                let c = &self
                    .session
                    .monitor
                    .as_ref()
                    .ok_or(self.lang.monitor_calibrate())?
                    .controls()
                    .calibration;
                if self.tools.page == Page::Calibrate {
                    if let Some(report) = c.report() {
                        let mut next = self.session.board().clone();
                        next.level_db = report
                            .level_db(next.level_db)
                            .ok_or(self.lang.weak_signal())?;
                        self.apply(next)?;
                        self.tools.back();
                    }
                } else {
                    c.begin();
                    self.tools.page = Page::Calibrate;
                }
            }
            KeyCode::Char('i' | 'I') if self.tools.page == Page::Calibrate => {
                let report = self
                    .session
                    .monitor
                    .as_ref()
                    .and_then(|m| m.controls().calibration.report())
                    .ok_or(self.lang.measuring())?;
                let mut next = self.session.board().clone();
                next.input_db = report.input_db().ok_or(self.lang.input_problem())?;
                self.apply(next)?;
                self.tools.back();
            }
            KeyCode::Char('w' | 'W') if matches!(self.tools.page, Page::Board | Page::Routing) => {
                self.tools.open(Page::Routing)
            }
            KeyCode::Char('d' | 'D') if matches!(self.tools.page, Page::Board | Page::Setlist) => {
                self.tools.open(Page::Setlist)
            }
            KeyCode::Char('x' | 'X') => self.tools.open(Page::Chain),
            KeyCode::Char('u' | 'U')
                if matches!(self.tools.page, Page::Board | Page::Jam | Page::Looper) =>
            {
                self.tools.open(Page::Looper)
            }
            KeyCode::Char('j' | 'J') => self.tools.open(Page::Jam),
            KeyCode::Char('l' | 'L') => self.browse(settings)?,
            KeyCode::Char('s' | 'S') => self.tools.begin_save(&self.session.board().name),
            KeyCode::Char('t' | 'T') => {
                self.tools.mix.tuner = !self.tools.mix.tuner;
                self.tools.page = Page::Jam;
            }
            KeyCode::Char('r' | 'R') => self.record(settings)?,
            KeyCode::F(n @ 2..=5) => self.recall(library::slot(&settings.home, n as usize - 1)?)?,
            KeyCode::Char(n @ '0'..='9') => {
                let index = (n as usize - '0' as usize + 9) % 10;
                self.recall(factory(index))?;
                self.tools.visit(library::Entry::Factory(index));
            }
            _ if self.tools.page != Page::Board => self.tool_key(k, settings)?,
            KeyCode::Char('f' | 'F') => self.deck.compact = !self.deck.compact,
            KeyCode::Tab | KeyCode::BackTab => {
                self.deck.knob = cycle(self.deck.knob, 4, k.code == KeyCode::Tab)
            }
            KeyCode::Char('[' | '{') => self.session.change(self.deck.knob, Some(-1))?,
            KeyCode::Char(']' | '}') => self.session.change(self.deck.knob, Some(1))?,
            KeyCode::Char('e' | 'E') => self.session.change(2, None)?,
            KeyCode::Enter => self.session.change(self.deck.knob, None)?,
            KeyCode::Up | KeyCode::Down if !self.session.inputs.is_empty() => {
                self.message.clear();
                let i = cycle(
                    self.session.input.index,
                    self.session.inputs.len(),
                    k.code == KeyCode::Down,
                );
                self.session
                    .input
                    .select(i, default_channel(self.session.inputs.get(i)), live);
            }
            KeyCode::Left | KeyCode::Right if !self.session.outputs.is_empty() => {
                self.message.clear();
                let i = cycle(
                    self.session.output.index,
                    self.session.outputs.len(),
                    k.code == KeyCode::Right,
                );
                self.session.output.select(i, 0, live);
            }
            KeyCode::Char('p' | 'P') if !self.session.outputs.is_empty() => {
                self.message.clear();
                self.session.output.channel = cycle(
                    self.session.output.channel,
                    self.session.outputs[self.session.output.index]
                        .channels
                        .div_ceil(2),
                    true,
                )
            }
            KeyCode::Char('c' | 'C') if !self.session.inputs.is_empty() => {
                self.message.clear();
                self.session.input.channel = cycle(
                    self.session.input.channel,
                    self.session.inputs[self.session.input.index].channels,
                    true,
                )
            }

            _ => {}
        }
        Ok(false)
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
    let writable = match library::initialize(&settings.home) {
        Ok(()) => true,
        Err(e) => {
            p.message = lang.home_readonly(e);
            false
        }
    };
    if let Err(e) = p.restore(&settings) {
        p.message = p.lang.resume_error(p.lang.describe(e.as_ref()));
    }
    let mut backup = if writable {
        recovery::Recovery::open(&mut p, &settings).unwrap_or_else(|err| {
            p.message = p.lang.home_readonly(err);
            None
        })
    } else {
        None
    };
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
            KeyCode::Char('r' | 'R') => p.recover(&settings),
            KeyCode::Char('d' | 'D') => recovery::discard(&settings),
            KeyCode::F(6) => {
                p.lang.toggle();
                continue;
            }
            _ => continue,
        };
        match action {
            Ok(()) => p.deck.recovering = false,
            Err(e) => p.message = p.lang.resume_error(p.lang.describe(e.as_ref())),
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
        dirty |=
            p.tools.compare.pending() || p.session.input.pending() || p.session.output.pending();
        let decoding = p.tools.decoding.is_some();
        if let Err(e) = p.poll_track() {
            p.message = p.lang.describe(e.as_ref());
        }
        dirty |= decoding != p.tools.decoding.is_some();
        if let Some(input) = &mut midi {
            if let Some(first) = input.poll() {
                dirty = true;
                let messages = std::iter::once(first)
                    .chain(std::iter::from_fn(|| input.poll()))
                    .take(512);
                if let Err(e) = p.midi_events(messages, &settings) {
                    p.message = p.lang.describe(e.as_ref());
                }
            }
        }
        if let Err(e) = p.session.poll() {
            dirty = true;
            if p.tools.page == Page::Calibrate {
                p.tools.back();
            }
            p.message = p.lang.describe(e.as_ref());
        }
        if let Some(m) = &mut p.session.monitor {
            if p.tools.mix.tuner {
                p.tools.note = m.practice.tuner.read();
            }
        }
        if let Err(e) = p.poll_match() {
            dirty = true;
            p.message = p.lang.describe(e.as_ref());
        }
        if let Some(copy) = &mut backup {
            if copy.poll(&p, &settings, dirty, Instant::now()).is_err() {
                p.message = p.lang.recovery_failed().into();
                dirty = true;
            }
        }
        let levels_changed = p.deck.tick(p.session.monitor.as_ref());
        display.refresh(&mut backend, &mut p, &settings, dirty, levels_changed)?;
        dirty = false;
        let deadline = Instant::now() + Duration::from_millis(if midi.is_some() { 16 } else { 50 });
        let action = loop {
            if (p.session.monitor.is_some()
                || midi.is_some()
                || backup.as_ref().is_some_and(recovery::Recovery::pending)
                || p.tools.decoding.is_some()
                || p.tools.compare.pending())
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
            Err(e) => p.message = p.lang.describe(e.as_ref()),
        }
        p.sync();
    }
    let stopped = p.session.stop();
    if let Some(mut copy) = backup {
        copy.finish(&p, &settings)
            .map_err(|e| p.lang.home_readonly(e))?;
    }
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
mod tests {
    mod acceptance;
    mod playing;
    mod recovery;
    use super::*;

    fn panel() -> Panel {
        let settings = Settings::default();
        Panel {
            lang: Language::default(),
            session: Session::new(
                factory(1),
                settings.format(),
                settings.gain_db,
                vec![],
                vec![],
            ),
            deck: Deck::new(),
            tools: Tools::default(),
            message: String::new(),
        }
    }
    #[test]
    fn incremental_meter_frames_match_full_redraws_and_preserve_hit_targets() {
        use ratatui_core::{backend::TestBackend, buffer::Buffer};
        let s = Settings::default();
        let mut p = panel();
        let mut display = display::Display::default();
        let mut backend = TestBackend::new(110, 34);
        for (w, h, compact) in [
            (110, 34, false),
            (188, 56, false),
            (188, 56, true),
            (40, 13, true),
            (68, 22, false),
        ] {
            backend.resize(w, h);
            p.deck.compact = compact;
            for lang in [Language::English, Language::Chinese] {
                p.lang = lang;
                p.tools.page = Page::Board;
                display
                    .refresh(&mut backend, &mut p, &s, true, false)
                    .unwrap();
                let hits = p.deck.hits.len();
                for level in [0.5, 1.01, 0.00002, 0.] {
                    p.deck.meters[0].level = level;
                    p.deck.meters[0].clip_until = (level > 1.).then(Instant::now);
                    p.deck.meters[1].level = level * 0.01;
                    display
                        .refresh(&mut backend, &mut p, &s, false, true)
                        .unwrap();
                    assert_eq!(hits, p.deck.hits.len());
                    let mut full = Buffer::empty(Rect::new(0, 0, w, h));
                    view::draw(&mut full, &mut p, &s);
                    assert_eq!(display.frame(), &full);
                }
                p.tools.page = Page::Chain;
                display
                    .refresh(&mut backend, &mut p, &s, true, false)
                    .unwrap();
                let frozen = display.frame().clone();
                p.deck.meters[0].level = 0.8;
                display
                    .refresh(&mut backend, &mut p, &s, false, true)
                    .unwrap();
                assert_eq!(display.frame(), &frozen);
            }
        }
    }

    #[test]
    fn diagnostics_and_limiter_warning_fit_both_languages_and_layouts() {
        use ratatui_core::buffer::Buffer;
        let mut p = panel();
        let settings = Settings::default();
        p.deck.limiting = true;
        for lang in [Language::English, Language::Chinese] {
            p.lang = lang;
            for (w, h) in [(40, 13), (110, 34)] {
                let mut buf = Buffer::empty(Rect::new(0, 0, w, h));
                p.tools.page = Page::Performance;
                view::draw(&mut buf, &mut p, &settings);
                let text = buf.content.iter().map(|c| c.symbol()).collect::<String>();
                for label in ["P99", "POST", "XRUN", lang.red_label()] {
                    assert!(text.replace(' ', "").contains(label), "{label} missing");
                }
                p.tools.page = Page::Board;
                buf.reset();
                view::draw(&mut buf, &mut p, &settings);
                let text = buf.content.iter().map(|c| c.symbol()).collect::<String>();
                assert!(text.contains("LIMIT"));
            }
        }
    }

    #[test]
    fn english_pages_and_live_language_switch() {
        use crossterm::event::MouseEvent;
        use ratatui_core::buffer::Buffer;

        let mut p = panel();
        let settings = Settings {
            home: "test-library".into(),
            ..Settings::default()
        };
        p.session.db = -11;
        p.session.muted = true;
        let render = |p: &mut Panel| {
            let mut buf = Buffer::empty(Rect::new(0, 0, 110, 34));
            view::draw(&mut buf, p, &settings);
            buf.content.iter().map(|c| c.symbol()).collect::<String>()
        };
        for (page, title) in [
            (Page::Board, "F6 EN"),
            (Page::Chain, "SIGNAL CHAIN"),
            (Page::Add, "ADD EFFECT"),
            (Page::Library, "LOCAL LIBRARY"),
            (Page::Jam, "PRACTICE"),
            (Page::Looper, "LOOPER"),
            (Page::Routing, "ROUTING"),
            (Page::Setlist, "SETLIST"),
            (Page::Scenes, "SCENES"),
            (Page::Calibrate, "GAIN CALIBRATION"),
            (Page::Save, "SAVE PRESET"),
        ] {
            p.tools.page = page;
            let screen = render(&mut p);
            assert!(screen.contains(title), "{page:?}");
            assert!(
                !screen
                    .chars()
                    .any(|ch| ('\u{4e00}'..='\u{9fff}').contains(&ch)),
                "{page:?}"
            );
        }

        p.tools.page = Page::Board;
        p.tools.begin_save("My 音色");
        p.tools.confirm = true;
        p.dispatch(KeyCode::F(6).into(), &settings).unwrap();
        assert_eq!(p.lang, Language::Chinese);
        assert!(render(&mut p).contains("SAVE AS"));
        assert_eq!(p.tools.page, Page::Save);
        assert_eq!(p.tools.name, "My 音色");
        assert!(p.tools.confirm);

        p.dispatch(KeyCode::Esc.into(), &settings).unwrap();
        p.tools.page = Page::Library;
        p.tools.query = Some("音色 ABC".into());
        let mut repeat = KeyEvent::from(KeyCode::F(6));
        repeat.kind = KeyEventKind::Repeat;
        p.dispatch(repeat, &settings).unwrap();
        assert_eq!(p.lang, Language::Chinese);
        for help in [false, true] {
            if help {
                assert_eq!(p.tools.query.as_deref(), Some("音色 ABC"));
                p.dispatch(KeyCode::Esc.into(), &settings).unwrap();
                p.dispatch(KeyCode::F(1).into(), &settings).unwrap();
            }
            let _ = render(&mut p);
            let (area, _) = p
                .deck
                .hits
                .iter()
                .find(|(_, hit)| matches!(hit, Hit::Key(KeyCode::F(6))))
                .unwrap();
            let click = Event::Mouse(MouseEvent {
                kind: MouseEventKind::Down(MouseButton::Left),
                column: area.x,
                row: area.y,
                modifiers: KeyModifiers::NONE,
            });
            let before = p.lang;
            assert!(!p.input(click, &settings).unwrap().unwrap());
            assert_ne!(before, p.lang);
            assert_eq!(p.deck.help, help);
        }
        assert_eq!(p.tools.page, Page::Library);
        assert_eq!(p.session.db, -11);
        assert!(p.session.muted);
    }

    #[test]
    fn layouts_fit_small_normal_and_wide_terminals() {
        use ratatui_core::buffer::Buffer;
        let mut p = panel();
        let s = Settings::default();
        for (w, h) in [
            (1, 1),
            (39, 12),
            (40, 13),
            (52, 15),
            (56, 16),
            (67, 21),
            (68, 22),
            (76, 22),
            (80, 24),
            (89, 27),
            (90, 28),
            (98, 32),
            (105, 34),
            (130, 41),
            (188, 56),
        ] {
            for lang in [Language::English, Language::Chinese] {
                p.lang = lang;
                for mode in 0..16 {
                    p.tools.page = match mode {
                        4 => Page::Chain,
                        5 => Page::Add,
                        6 => Page::Library,
                        7 => Page::Jam,
                        8 => Page::Save,
                        9 => Page::Calibrate,
                        10 => Page::Compare,
                        11 => Page::Performance,
                        12 => Page::Scenes,
                        13 => Page::Looper,
                        14 => Page::Routing,
                        15 => Page::Setlist,
                        _ => Page::Board,
                    };
                    p.session = Session::new(
                        if mode == 1 {
                            Preset::external(
                                Some(std::path::Path::new("很长的模型名字\x1b[2J\n.nam")),
                                None,
                                false,
                            )
                        } else {
                            factory(1)
                        },
                        s.format(),
                        s.gain_db,
                        vec![],
                        vec![],
                    );
                    p.deck.compact = mode == 2;
                    p.deck.help = mode == 3;
                    let area = Rect::new(0, 0, w, h);
                    let mut buf = Buffer::empty(area);
                    view::draw(&mut buf, &mut p, &s);
                    assert!(buf
                        .content
                        .iter()
                        .all(|c| !c.symbol().chars().any(char::is_control)));
                    assert!(p
                        .deck
                        .hits
                        .iter()
                        .all(|(r, _)| r.right() <= w && r.bottom() <= h));
                    if w >= 40 && h >= 13 {
                        let (switch, _) = p
                            .deck
                            .hits
                            .iter()
                            .find(|(_, hit)| matches!(hit, Hit::Key(KeyCode::F(6))))
                            .expect("every page should offer language switching");
                        if !p.deck.help {
                            for (area, hit) in &p.deck.hits {
                                if !matches!(hit, Hit::Key(KeyCode::F(6))) {
                                    assert!(
                                        !area.intersects(*switch),
                                        "overlapping language button at {w} × {h}"
                                    );
                                }
                            }
                        }
                    }
                    if w >= 40 && h >= 13 && p.tools.page == Page::Chain {
                        for kind in Kind::ALL {
                            assert_eq!(
                                p.deck
                                    .hits
                                    .iter()
                                    .filter(|(_, hit)| matches!(hit,Hit::Bank(k) if k==kind))
                                    .count(),
                                1
                            );
                        }
                    }
                    if w >= 40 && !p.deck.help && p.tools.page == Page::Board {
                        assert_eq!(
                            p.deck
                                .hits
                                .iter()
                                .filter(|(_, a)| matches!(a, Hit::Knob(_)))
                                .count(),
                            4
                        );
                        assert_eq!(
                            p.deck
                                .hits
                                .iter()
                                .filter(|(_, a)| matches!(a, Hit::Switch(_)))
                                .count(),
                            4
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn file_pedal_choices_render_and_failed_changes_keep_the_old_setting() {
        let settings = Settings::default();
        let mut p = panel();
        let missing =
            std::env::temp_dir().join(format!("rl-{}-unavailable.nam", std::process::id()));
        let mut board =
            Preset::external(Some(&missing), Some(&missing.with_extension("wav")), false);
        board.lanes[0][0].set(2, 2);
        board.lanes[0][1].set(1, 1);
        board.lanes[0][1].set(2, 1);
        p.session = Session::new(board.clone(), settings.format(), 0, vec![], vec![]);
        p.tools.page = Page::Chain;
        for (w, h) in [(52, 16), (80, 24), (130, 40)] {
            for (row, knob, label) in [(1, 2, "Reference"), (2, 1, "8192"), (2, 2, "On")] {
                p.tools.select(0, row);
                for _ in 0..knob {
                    p.dispatch(KeyCode::Tab.into(), &settings).unwrap();
                }
                let mut buf = ratatui_core::buffer::Buffer::empty(Rect::new(0, 0, w, h));
                view::draw(&mut buf, &mut p, &settings);
                let text: String = buf.content.iter().map(|cell| cell.symbol()).collect();
                assert!(text.contains(label), "{w}x{h} missing {label}");
                let (r, _) = p
                    .deck
                    .hits
                    .iter()
                    .find(|(_, hit)| matches!(hit,Hit::Parameter(i) if *i==knob))
                    .unwrap();
                let scroll = Event::Mouse(crossterm::event::MouseEvent {
                    kind: MouseEventKind::ScrollDown,
                    column: r.x + 1,
                    row: r.y,
                    modifiers: KeyModifiers::NONE,
                });
                assert!(p.input(scroll, &settings).unwrap().is_err());
                assert_eq!(p.session.board(), &board);
            }
        }
    }

    #[test]
    fn dual_delay_knobs_follow_tabs_and_clickable_pages() {
        let mut p = panel();
        let settings = Settings::default();
        p.recall(factory(4)).unwrap();
        p.tools.page = Page::Chain;
        p.tools.select(2, 1);
        for (w, h) in [(52, 16), (80, 24), (104, 28), (130, 40)] {
            for i in 0..9 {
                let mut buf = ratatui_core::buffer::Buffer::empty(Rect::new(0, 0, w, h));
                view::draw(&mut buf, &mut p, &settings);
                assert_eq!(p.tools.param, i);
                assert!(p
                    .deck
                    .hits
                    .iter()
                    .any(|(_, hit)| matches!(hit, Hit::Parameter(k) if *k == i)));
                p.dispatch(KeyCode::Tab.into(), &settings).unwrap();
            }
        }
        assert_eq!(p.tools.param, 0);
        let mut buf = ratatui_core::buffer::Buffer::empty(Rect::new(0, 0, 130, 40));
        view::draw(&mut buf, &mut p, &settings);
        let (r, _) = p
            .deck
            .hits
            .iter()
            .find(|(_, hit)| matches!(hit, Hit::Parameter(3)))
            .unwrap();
        let click = Event::Mouse(crossterm::event::MouseEvent {
            kind: MouseEventKind::Down(MouseButton::Left),
            column: r.x + 1,
            row: r.y,
            modifiers: KeyModifiers::NONE,
        });
        assert!(!p.input(click, &settings).unwrap().unwrap());
        assert_eq!(p.tools.param, 3);
        p.dispatch(KeyCode::Right.into(), &settings).unwrap();
        assert_eq!(p.session.board().lanes[2][0].values[3], 41);
        p.dispatch(KeyCode::BackTab.into(), &settings).unwrap();
        assert_eq!(p.tools.param, 2);
    }

    #[test]
    fn dragging_from_the_bank_previews_then_commits_once_and_can_be_cancelled() {
        use crossterm::event::MouseEvent;
        use MouseEventKind::{Down, Drag, Up};
        let mut p = panel();
        let settings = Settings::default();
        p.tools.page = Page::Chain;
        let draw = |p: &mut Panel| {
            view::draw(
                &mut ratatui_core::buffer::Buffer::empty(Rect::new(0, 0, 104, 28)),
                p,
                &settings,
            );
        };
        let pointer = |p: &mut Panel, kind, (column, row)| {
            let event = Event::Mouse(MouseEvent {
                kind,
                column,
                row,
                modifiers: KeyModifiers::NONE,
            });
            assert!(!p.input(event, &settings).unwrap().unwrap());
            draw(p);
        };
        draw(&mut p);
        let find = |accept: fn(Hit) -> bool| {
            let (rect, _) = p.deck.hits.iter().find(|(_, hit)| accept(*hit)).unwrap();
            (rect.x + 1, rect.y)
        };
        let chorus = find(|h| matches!(h, Hit::Bank(Kind::Chorus)));
        let b = find(|h| matches!(h, Hit::Pedal(Slot { lane: 1, index: 0 })));
        let a = find(|h| matches!(h, Hit::Pedal(Slot { lane: 0, index: 0 })));
        let left = MouseButton::Left;
        pointer(&mut p, Down(left), chorus);
        pointer(&mut p, Drag(left), b);
        assert!(p.session.board().lanes[1].is_empty());
        pointer(&mut p, Up(left), b);
        assert_eq!(p.session.board().lanes[1].len(), 1);
        let saved = p.session.board().clone();
        pointer(&mut p, Down(left), b);
        pointer(&mut p, Drag(left), a);
        pointer(&mut p, Up(left), (0, 0));
        assert_eq!(p.session.board(), &saved);
        pointer(&mut p, Down(left), b);
        pointer(&mut p, Up(left), a);
        assert!(p.session.board().lanes[1].is_empty());
        assert_eq!(p.session.board().lanes[0][0], saved.lanes[1][0]);
    }

    #[test]
    fn monitoring_starts_at_unity_with_stream_closed() {
        let mut p = panel();
        assert!(p.session.monitor.is_none());
        assert_eq!(p.session.db, 0);
        p.recall(factory(4)).unwrap();
        assert_eq!(p.session.db, 0);
    }

    #[test]
    fn master_keys_stop_at_symmetric_limits() {
        let mut p = panel();
        let s = Settings::default();
        for (key, count, target) in [('+', 61, 60), ('-', 121, -60), ('+', 60, 0)] {
            for _ in 0..count {
                p.dispatch(KeyCode::Char(key).into(), &s).unwrap();
            }
            assert_eq!(p.session.db, target);
        }
        assert!(!p.session.dirty());
    }

    #[test]
    fn presets_and_individual_switches_preserve_master_and_mute() {
        let mut p = panel();
        p.session.muted = true;
        p.session.db = -24;
        p.session.change(0, None).unwrap();
        p.session.change(1, None).unwrap();
        p.session.change(2, None).unwrap();
        assert!(
            p.session.dials().drive_off && p.session.dials().tone_off && p.session.dials().echo
        );
        p.recall(factory(2)).unwrap();
        assert_eq!(*p.session.board(), factory(2));
        assert!(p.session.muted);
        assert_eq!(p.session.db, -24);
        p.deck.knob = 2;
        for _ in 0..100 {
            p.session.change(2, Some(-1)).unwrap();
        }
        assert_eq!(p.session.dials().level, 0);
        assert!(!p.session.dials().echo);
        p.session.change(2, None).unwrap();
        assert!(p.session.dials().echo && p.session.dials().level > 0);
    }

    #[test]
    fn peak_decays_and_clip_indicator_expires() {
        let now = Instant::now();
        let mut meter = Meter::default();
        meter.tick(1., now, 0.);
        meter.tick(0., now + Duration::from_millis(200), 0.5);
        assert_eq!(meter.level, 0.5);
        assert!(meter.clip_until.is_some());
        meter.tick(0., now + Duration::from_secs(1), 0.1);
        assert!(meter.clip_until.is_none());
    }
}
