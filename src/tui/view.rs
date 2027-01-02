mod audition;
mod browser;
mod chain;
mod looper;
mod pages;
mod performance;
mod practice;
mod scenes;
use super::{dial, is_stomp, Hit, KeyCode, Language, Meter, Page, Panel, Settings, FACTORY};
use crate::terminal_text::TerminalText;
use ratatui_core::{
    buffer::Buffer,
    layout::Rect,
    style::{Color, Modifier, Style},
};
use rifflumen::session::MASTER_LIMIT_DB;
use std::path::Path;
use unicode_width::UnicodeWidthStr;

const BG: Color = Color::Rgb(15, 18, 23);
const BAR: Color = Color::Rgb(24, 28, 35);
const TILE: Color = Color::Rgb(30, 35, 43);
const KEY: Color = Color::Rgb(46, 53, 63);
pub(super) const RAIL: Color = Color::Rgb(69, 78, 92);
pub(super) const DIM: Color = Color::Rgb(154, 166, 181);
pub(super) const INK: Color = Color::Rgb(240, 241, 234);
const AMBER: Color = Color::Rgb(255, 166, 82);
const JADE: Color = Color::Rgb(99, 224, 174);
const BLUE: Color = Color::Rgb(120, 190, 253);
const LILAC: Color = Color::Rgb(190, 161, 255);
const RED: Color = Color::Rgb(255, 104, 105);

fn meter_label(m: &Meter, limiting: bool) -> (String, Color) {
    if limiting {
        ("LIMIT".into(), AMBER)
    } else if m.clip_until.is_some() {
        ("CLIP".into(), RED)
    } else if m.level < 0.00001 {
        ("— dBFS".into(), JADE)
    } else {
        (format!("{:.1} dBFS", 20. * m.level.log10()), JADE)
    }
}

fn bold(fg: Color) -> Style {
    Style::new().fg(fg).add_modifier(Modifier::BOLD)
}

fn label(path: Option<&Path>) -> String {
    path.and_then(Path::file_name)
        .map_or_else(|| "—".into(), |p| p.to_string_lossy().into_owned())
}

fn width(s: &str) -> u16 {
    s.width().min(u16::MAX as usize) as u16
}

struct Screen<'a> {
    lang: Language,
    buf: &'a mut Buffer,
    hits: Vec<(Rect, Hit)>,
    mono: bool,
    meter_area: Rect,
}

impl Screen<'_> {
    fn paint(&mut self, area: Rect, bg: Color) {
        self.buf.set_style(area, Style::new().bg(bg));
    }

    fn text(&mut self, x: u16, y: u16, len: u16, s: &str, style: impl Into<Style>) {
        if x >= self.buf.area.width || y >= self.buf.area.height || len == 0 {
            return;
        }
        let len = len.min(self.buf.area.width - x);
        let cleaned;
        let s = if s.chars().any(char::is_control) {
            cleaned = s.chars().filter(|c| !c.is_control()).collect::<String>();
            &cleaned
        } else {
            s
        };
        let style = style.into();
        let clipped = width(s) > len;
        self.buf
            .set_stringn(x, y, s, (len - u16::from(clipped)) as usize, style);
        if clipped {
            self.buf.set_string(x + len - 1, y, "…", style);
        }
    }

    fn center(&mut self, area: Rect, s: &str, style: impl Into<Style>) {
        let dx = area.width.saturating_sub(width(s)) / 2;
        self.text(area.x + dx, area.y + area.height / 2, area.width, s, style);
    }

    fn button(&mut self, rect: Rect, s: &str, bg: Color, fg: Color, key: char) {
        self.paint(rect, bg);
        if self.mono && fg == BG {
            self.buf
                .set_style(rect, Style::new().add_modifier(Modifier::REVERSED));
        }
        self.center(rect, s, bold(fg));
        self.hits.push((rect, Hit::Key(KeyCode::Char(key))));
    }

    fn header(&mut self, p: &Panel, _s: &Settings, pad: u16, h: u16) {
        let w = self.buf.area.width;
        let y = h / 2;
        self.paint(Rect::new(0, 0, w, h), BAR);
        self.text(pad, y, 4, "▂▅█▃", AMBER);
        self.text(pad + 6, y, 10, "RIFFLUMEN", bold(INK));
        // Keep a fixed-size language target in both locales.
        let switch = Rect::new(pad + 17, y, 7, 1);
        self.paint(switch, KEY);
        self.center(switch, self.lang.language_button(), bold(BLUE));
        self.hits.push((switch, Hit::Key(KeyCode::F(6))));
        let live = p.session.is_monitoring();
        let (state, color) = if live {
            ("● LIVE", JADE)
        } else if p.session.is_playing() {
            ("▶ PLAY", JADE)
        } else {
            ("■ STOP", DIM)
        };
        let status = p.session.monitor_status();
        let rec = status.is_some_and(|m| m.recording);
        let mut right = w - pad;
        if p.tools.typing() {
            // Only advertise controls that won't add characters to the field.
            for (key, text) in [
                (KeyCode::Esc, self.lang.back_button()),
                (KeyCode::F(1), "F1"),
            ] {
                right -= width(text);
                let area = Rect::new(right, y, width(text), 1);
                self.center(area, text, bold(DIM));
                self.hits.push((area, Hit::Key(key)));
                right -= 2;
            }
            let mut next = pad + 26;
            for (show, label, tint) in [
                (rec, "● REC", RED),
                (p.session.muted(), "MUTE", RED),
                (p.session.bypassed(), "BYPASS", AMBER),
                (!rec, state, color),
            ] {
                if show && next + width(label) <= right {
                    self.text(next, y, width(label), label, bold(tint));
                    next += width(label) + 2;
                }
            }
            return;
        }
        for (key, text) in [
            ('q', self.lang.quit_button()),
            ('?', self.lang.help_button()),
        ] {
            if w >= 68 || key == '?' {
                let text = if w < 46 { " ? " } else { text };
                right -= width(text);
                self.button(Rect::new(right, y, width(text), 1), text, BAR, DIM, key);
                right -= 1;
            }
        }
        let xruns = status.map_or(0, |m| m.xruns);
        if w >= 56 {
            let text = if xruns > 999 {
                "XRUN 999+".into()
            } else {
                format!("XRUN {xruns}")
            };
            right = right.saturating_sub(width(&text) + 2);
            self.text(
                right,
                y,
                width(&text),
                &text,
                if xruns > 0 { RED } else { DIM },
            );
        }
        let format = p.session.format();
        let info = format!("{} kHz   {} fr", format.rate as f32 / 1000., format.size);
        if right >= pad + 37 + width(&info) {
            right -= width(&info) + 3;
            self.text(right, y, width(&info), &info, DIM);
        }
        self.button(Rect::new(right - 9, y, 8, 1), state, BAR, color, ' ');
        let tail = (right - 10).saturating_sub(if rec && p.session.muted() && w >= 90 {
            15
        } else if rec || p.session.muted() || p.session.bypassed() {
            9
        } else {
            0
        });
        let mut next = pad + 26;
        if p.session.alternate().is_some() && next + 6 <= tail {
            let (tag, tint) = if p.session.side_b() {
                ("F7 B", BLUE)
            } else {
                ("F7 A", AMBER)
            };
            let slot = Rect::new(next, y, 6, 1);
            self.paint(slot, KEY);
            self.center(slot, tag, bold(tint));
            self.hits.push((slot, Hit::Key(KeyCode::F(7))));
            next += 7;
        }
        if p.session.comparison().enabled && next + 9 <= tail {
            let cmp = p.session.comparison();
            let tag = if cmp.pending() {
                "MATCH …".into()
            } else {
                format!("N {:+.1}dB", cmp.trim)
            };
            let slot = Rect::new(next, y, 9, 1);
            self.paint(slot, KEY);
            self.center(slot, &tag, bold(JADE));
            self.hits.push((slot, Hit::Key(KeyCode::F(8))));
            next += 10;
        }
        if matches!(p.tools.page, Page::Board | Page::Scenes) && next + 10 <= tail {
            let board = p.session.board();
            let active = (0..3).find(|&i| board.scene_matches(i));
            let title = active.map_or_else(
                || self.lang.scenes_button().to_string(),
                |i| format!("V   S{}", i + 1),
            );
            self.button(Rect::new(next, y, 10, 1), &title, KEY, LILAC, 'v');
        }
        if rec || p.session.muted() || p.session.bypassed() {
            let text = if rec && p.session.muted() && w >= 90 {
                " ● REC | MUTE "
            } else if rec {
                " ● REC "
            } else if p.session.muted() {
                " MUTE "
            } else {
                " BYPASS "
            };
            if right >= pad + 35 + width(text) {
                self.button(
                    Rect::new(right - 11 - width(text), y, width(text), 1),
                    text,
                    if p.session.muted() || rec { RED } else { AMBER },
                    BG,
                    if rec {
                        'r'
                    } else if p.session.muted() {
                        'm'
                    } else {
                        'b'
                    },
                );
            }
        }
    }

    // Seven pixel high lettering packed into four terminal rows.
    fn title(&mut self, x: u16, y: u16, name: &str, color: Color) {
        for (i, c) in name.chars().enumerate() {
            let glyph = match c {
                'B' => [30, 17, 17, 30, 17, 17, 30, 0],
                'G' => [14, 17, 16, 23, 17, 17, 14, 0],
                'V' => [17, 17, 17, 17, 17, 10, 4, 0],
                'W' => [17, 17, 17, 21, 21, 21, 10, 0],
                'Y' => [17, 17, 10, 4, 4, 4, 4, 0],
                'A' => [14, 17, 17, 31, 17, 17, 17, 0],
                'C' => [15, 16, 16, 16, 16, 16, 15, 0],
                'D' => [30, 17, 17, 17, 17, 17, 30, 0],
                'E' => [31, 16, 16, 30, 16, 16, 31, 0],
                'H' => [17, 17, 17, 31, 17, 17, 17, 0],
                'I' => [31, 4, 4, 4, 4, 4, 31, 0],
                'K' => [17, 18, 20, 24, 20, 18, 17, 0],
                'T' => [31, 4, 4, 4, 4, 4, 4, 0],
                'L' => [16, 16, 16, 16, 16, 16, 31, 0],
                'M' => [17, 27, 21, 21, 17, 17, 17, 0],
                'N' => [17, 25, 25, 21, 19, 19, 17, 0],
                'P' => [30, 17, 17, 30, 16, 16, 16, 0],
                'R' => [30, 17, 17, 30, 20, 18, 17, 0],
                'S' => [15, 16, 16, 14, 1, 1, 30, 0],
                'U' => [17, 17, 17, 17, 17, 17, 14, 0],
                _ => [0; 8],
            };
            for row in 0..4 {
                for col in 0..5 {
                    let bit = 16 >> col;
                    let half = usize::from(glyph[2 * row] & bit != 0)
                        + usize::from(glyph[2 * row + 1] & bit != 0) * 2;
                    self.buf[(x + i as u16 * 6 + col, y + row as u16)]
                        .set_char([' ', '▀', '▄', '█'][half])
                        .set_fg(color);
                }
            }
        }
    }

    fn presets(&mut self, p: &Panel, _s: &Settings, area: Rect) {
        let Rect {
            x,
            y,
            width: w,
            height: h,
        } = area;
        let name = p.session.board().name.as_str();
        let selected = FACTORY.iter().position(|&n| n == name);
        let changed = if p.session.dirty() {
            self.lang.modified()
        } else {
            ""
        };
        let tag = selected.map_or_else(|| "USER".into(), |i| format!("PRESET  {:02}", i + 1));
        let big = h >= 8;
        if big {
            self.text(x, y, w, &tag, bold(AMBER));
            let inset = width(&tag) + 3;
            self.text(
                x + inset,
                y,
                w.saturating_sub(inset),
                &format!("{} FX{changed}", p.session.board().pedals().count()),
                DIM,
            );
        }
        let color = if p.session.bypassed() { DIM } else { INK };
        if h >= 5 && selected.is_some() && name.len() * 6 <= w as usize + 1 {
            self.title(x, y + if big { 2 } else { 0 }, name, color);
        } else {
            let line = y + if h >= 5 { 2 } else { 0 };
            self.text(x, line, w, &format!("{tag}   {name}{changed}"), bold(color));
            if h >= 6 {
                let files = p
                    .session
                    .board()
                    .pedals()
                    .filter_map(|f| f.file.as_deref().map(|p| label(Some(p))))
                    .collect::<Vec<_>>();
                self.text(x, line + 1, w, &files.join("    "), DIM);
            }
        }
        let bank = if selected.is_some_and(|i| i >= 5) {
            5
        } else {
            0
        };
        let step = (w + 1) / 5;
        let short = [
            "CLN", "CRN", "LD", "SPC", "STK", "BAS", "GLS", "HVY", "SWL", "DUL",
        ];
        for j in 0..5 {
            let n = bank + j;
            let key = (n + 1) % 10;
            let title = if step >= FACTORY[n].len() as u16 + 3 {
                format!("{} {}", key, FACTORY[n])
            } else if n == 5 && step >= 7 {
                "6 BASS".to_owned()
            } else if step >= 6 {
                format!("{} {}", key, short[n])
            } else {
                format!("{}{}", key, short[n])
            };
            self.button(
                Rect::new(x + j as u16 * step, y + h - 1, step - 1, 1),
                &title,
                if selected == Some(n) { AMBER } else { TILE },
                if selected == Some(n) { BG } else { DIM },
                (b'0' + key as u8) as char,
            );
        }
    }

    fn level(&mut self, m: &Meter, x: u16, y: u16, w: u16) {
        let db = 20. * m.level.log10();
        let n = ((db + 60.) / 60. * w as f32).round().clamp(0., w as f32) as u16;
        for j in 0..w {
            let percent = (100 * j as u32) / w as u32;
            let color = if j >= n {
                KEY
            } else if percent >= 95 {
                RED
            } else if percent >= 80 {
                AMBER
            } else {
                JADE
            };
            self.buf[(x + j, y)]
                .set_char(if self.mono && j >= n { '░' } else { '▉' })
                .set_fg(color);
        }
    }

    fn meters(&mut self, p: &Panel, area: Rect) {
        self.meter_area = area;
        let Rect {
            x,
            y,
            width: w,
            height: h,
        } = area;
        for i in 0..2 {
            let m = &p.deck.meters[i];
            let row = y + i as u16 * (h - 2);
            let (tag, chan, device, key) = route(p, i);
            let (val, color) = meter_label(m, i == 1 && p.deck.limiting);
            self.text(x, row, 3, tag, bold(INK));
            let len = width(&chan);
            self.button(Rect::new(x + 4, row, len, 1), &chan, KEY, INK, key);
            let label_x = x + len + 6;
            if w > len + 20 {
                let max = w - len - 19;
                let label = if device == "Ampero II Stomp Audio" && max < 21 {
                    if max >= 15 {
                        "Ampero II Stomp"
                    } else {
                        "Ampero II"
                    }
                } else {
                    device
                };
                self.text(label_x, row, max, label, DIM);
            }
            self.text(x + w - width(&val), row, width(&val), &val, bold(color));
            self.level(m, x, row + 1, w);
        }
        if h >= 7 {
            for (pos, n) in [
                (0, "-60"),
                (30, "-42"),
                (60, "-24"),
                (80, "-12"),
                (90, "-6"),
                (100, "0"),
            ] {
                let offset = (w - 1) as u32 * pos / 100;
                self.text(
                    x + (offset as u16).saturating_sub(width(n) / 2),
                    y + (h - 1) / 2,
                    3,
                    n,
                    DIM,
                );
            }
        }
    }
}

fn route(p: &Panel, i: usize) -> (&'static str, String, &str, char) {
    let (tag, chan, d, key) = if i == 0 {
        (
            "IN",
            format!(" CH {:02} ", p.session.input().channel + 1),
            p.session.inputs().get(p.session.input().index),
            'c',
        )
    } else {
        let first = p.session.output().channel * 2 + 1;
        let d = p.session.outputs().get(p.session.output().index);
        let ch = if d.is_some_and(|d| d.channels > first) {
            format!(" CH {first:02}–{:02} ", first + 1)
        } else {
            format!(" CH {first:02} ")
        };
        ("OUT", ch, d, 'p')
    };
    #[cfg(windows)]
    let empty = p.lang.no_asio();
    #[cfg(not(windows))]
    let empty = p.lang.no_device();
    (tag, chan, d.map_or(empty, |d| d.name.as_str()), key)
}

struct Knob {
    title: &'static str,
    label: &'static str,
    value: String,
    amount: f32,
    color: Color,
}

fn knobs(p: &Panel, _s: &Settings) -> [Knob; 4] {
    let patch = p.session.dials();
    [
        Knob {
            title: if !patch.external { "DRIVE" } else { "TRIM" },
            label: if patch.drive_percent {
                p.lang.amp_gain()
            } else if !patch.external {
                p.lang.drive_gain()
            } else {
                p.lang.input_gain()
            },
            value: if patch.drive_percent {
                format!("{} %", patch.drive)
            } else {
                format!("{:+} dB", patch.drive)
            },
            amount: if patch.drive_percent {
                patch.drive as f32 / 100.
            } else {
                (patch.drive as f32 + 36.) / 54.
            },
            color: AMBER,
        },
        Knob {
            title: "TONE",
            label: p.lang.brightness(),
            value: format!("{} %", patch.tone),
            amount: patch.tone as f32 / 100.,
            color: JADE,
        },
        Knob {
            title: if patch.linked_space { "AMBI" } else { "ECHO" },
            label: if patch.linked_space {
                p.lang.delay_reverb()
            } else {
                p.lang.echo_level()
            },
            value: format!("{} %", patch.level),
            amount: patch.level as f32 / 100.,
            color: LILAC,
        },
        Knob {
            title: "MASTER",
            label: p.lang.master(),
            value: format!("{:+} dB", p.session.master_db()),
            amount: (p.session.master_db() + MASTER_LIMIT_DB) as f32 / (2 * MASTER_LIMIT_DB) as f32,
            color: if p.session.master_db() >= 20 {
                AMBER
            } else {
                BLUE
            },
        },
    ]
}

fn column(area: Rect, gap: u16, i: u16) -> Rect {
    let w = (area.width + gap) as u32;
    let start = (w * i as u32 / 4) as u16;
    let end = (w * (i + 1) as u32 / 4) as u16;
    Rect::new(area.x + start, area.y, end - start - gap, area.height)
}

impl Screen<'_> {
    fn controls(&mut self, p: &Panel, s: &Settings, area: Rect) {
        let gap = if area.width >= 90 { 3 } else { 1 };
        let h = area.height;
        for (i, k) in knobs(p, s).iter().enumerate() {
            let a = column(area, gap, i as u16);
            let (x, y, w) = (a.x, a.y, a.width);
            let focus = i == p.deck.knob;
            let active = match i {
                0 => !p.session.bypassed() && !p.session.dials().drive_off,
                1 => !p.session.bypassed() && !p.session.dials().tone_off,
                2 => !p.session.bypassed() && p.session.dials().echo,
                _ => !p.session.muted(),
            };
            let accent = if active { k.color } else { DIM };
            let bg = if focus { KEY } else { TILE };
            self.paint(a, bg);
            self.hits.push((a, Hit::Knob(i)));
            if i > 0 && gap == 3 && h >= 7 {
                self.text(x - 3, y + h / 2, 3, "─▶─", RAIL);
            }
            let cap = Rect::new(x, y, w, 1);
            self.hits.push((cap, Hit::Switch(i)));
            if focus {
                self.paint(cap, k.color);
                if self.mono {
                    self.buf
                        .set_style(cap, Style::new().add_modifier(Modifier::REVERSED));
                }
            }
            let fg = if focus { BG } else { accent };
            if h >= 7 && w >= 17 {
                self.text(x + 2, y, 10, k.title, bold(fg));
                let light = if active { "● ON" } else { "○ OFF" };
                self.text(x + w - 2 - width(light), y, 5, light, bold(fg));
            } else {
                let led = if active { "●" } else { "○" };
                self.center(cap, &format!("{led} {}", k.title), bold(fg));
            }
            if h >= 8 {
                let dial_h = (h - if h >= 11 { 5 } else { 3 }).min((w - 2) / 2).min(16);
                let top = y + 1 + (h - 1 - dial_h - if h >= 11 { 2 } else { 1 }) / 2;
                dial::draw(
                    self.buf,
                    Rect::new(x + (w - 2 * dial_h) / 2, top, dial_h * 2, dial_h),
                    k.amount,
                    accent,
                );
                let title_y = top + dial_h;
                self.center(
                    Rect::new(x, title_y, w, 1),
                    &k.value,
                    bold(if focus { k.color } else { INK }),
                );
                if h >= 11 {
                    self.center(Rect::new(x, title_y + 1, w, 1), k.label, DIM);
                }
            } else {
                if h >= 3 {
                    let n = w - 4;
                    let filled = (n as f32 * k.amount).round() as u16;
                    for j in 0..n {
                        self.buf[(x + 2 + j, y + (h - 1) / 2)]
                            .set_char('━')
                            .set_fg(if j < filled { accent } else { RAIL });
                    }
                }
                self.center(
                    Rect::new(x, y + h - 1 - u16::from(h >= 5), w, 1),
                    &k.value,
                    bold(INK),
                );
            }
        }
    }

    fn switches(&mut self, p: &Panel, area: Rect) {
        let switches = [
            (
                self.lang.space(),
                self.lang.monitor(),
                p.session.is_monitoring(),
                JADE,
                ' ',
            ),
            ("B", self.lang.bypass(), p.session.bypassed(), AMBER, 'b'),
            (
                "E",
                if p.session.dials().linked_space {
                    self.lang.ambience()
                } else {
                    self.lang.echo()
                },
                p.session.dials().echo && !p.session.bypassed(),
                LILAC,
                'e',
            ),
            ("M", self.lang.mute(), p.session.muted(), RED, 'm'),
        ];
        for (i, (code, name, on, color, key)) in switches.into_iter().enumerate() {
            let a = column(area, if area.width >= 90 { 3 } else { 1 }, i as u16);
            let led = if on { "●" } else { "○" };
            let title = if a.width >= 5 + width(code) + width(name) {
                format!("{led}  {code}  {name}")
            } else if i == 0 && a.width < width(code) + width(name) + 1 {
                self.lang.space_short().to_owned()
            } else {
                format!("{code} {name}")
            };
            self.button(
                a,
                &title,
                if on { color } else { TILE },
                if on { BG } else { DIM },
                key,
            );
        }
    }

    fn status(&mut self, p: &Panel, y: u16, pad: u16) {
        let (msg, color) = if p.session.input().pending() || p.session.output().pending() {
            (self.lang.switching(), AMBER)
        } else if !p.message.is_empty() {
            (p.message.as_str(), RED)
        } else if p.session.muted() {
            (self.lang.muted(), RED)
        } else if p.session.bypassed() {
            (self.lang.bypassed(), AMBER)
        } else if p.session.output().channel != 0
            && p.session
                .outputs()
                .get(p.session.output().index)
                .is_some_and(|d| is_stomp(&d.name, d.channels))
        {
            (self.lang.ampero_out(), AMBER)
        } else if p.session.locks().compensation() != [0; 4] {
            let held = p.session.locks().count() > 0;
            let hint = match (self.lang, held) {
                (Language::Chinese, true) => "输入 EQ 和全局锁定 | Ctrl+G 清除",
                (Language::Chinese, false) => "输入 EQ 已启用 | Ctrl+G 归零",
                (Language::English, true) => "Input EQ + locks | Ctrl+G clears both",
                (Language::English, false) => "Input EQ active | Ctrl+G resets EQ",
            };
            (hint, AMBER)
        } else if p.session.locks().count() > 0 {
            (
                if self.lang == Language::Chinese {
                    "全局锁定中 | Ctrl+G 全部解锁"
                } else {
                    "Global locks active | Ctrl+G releases all"
                },
                AMBER,
            )
        } else if !p.session.is_monitoring() {
            (self.lang.start_hint(), AMBER)
        } else if p
            .session
            .inputs()
            .get(p.session.input().index)
            .is_some_and(|d| is_stomp(&d.name, d.channels))
        {
            (self.lang.ampero_in(), DIM)
        } else {
            ("", DIM)
        };
        self.text(pad, y, self.buf.area.width - pad * 2, msg, color);
    }

    fn legend(&mut self, y: u16, pad: u16, items: &[(&str, &str)]) {
        let w = self.buf.area.width;
        let mut x = pad;
        for (code, name) in items {
            let dx = width(code) + 1 + width(name);
            if x + dx > w - pad {
                break;
            }
            if let Some(c) = code
                .chars()
                .next()
                .filter(|c| code.len() == 1 && c.is_ascii_alphabetic())
            {
                self.hits.push((
                    Rect::new(x, y, dx, 1),
                    Hit::Key(KeyCode::Char(c.to_ascii_lowercase())),
                ));
            }
            self.text(x, y, width(code), code, bold(INK));
            self.text(x + width(code) + 1, y, width(name), name, DIM);
            x += dx + if w >= 100 { 4 } else { 2 };
        }
    }

    fn board(&mut self, p: &Panel, s: &Settings, pad: u16) {
        let (w, h) = (self.buf.area.width, self.buf.area.height);
        let wide = w >= 90 && h >= 28;
        let bar = if h >= 32 { 3 } else { 1 };
        self.header(p, s, pad, bar);
        let content = w - pad * 2;
        let hero_y = bar + if h >= 40 { 2 } else { 1 };
        let hero_h = if wide {
            8
        } else if w >= 76 {
            6
        } else {
            5
        };
        let split = if wide {
            (content * 2 / 5).max(36)
        } else if w >= 76 {
            (content * 2 / 5).max(35)
        } else {
            28
        };
        let left = Rect::new(pad, hero_y, split, hero_h);
        self.presets(p, s, left);
        let gap = if w >= 100 { 6 } else { 3 };
        self.meters(
            p,
            Rect::new(pad + split + gap, hero_y, content - split - gap, hero_h),
        );
        let line_y = hero_y + hero_h + if h >= 40 { 2 } else { 1 };
        self.text(pad, line_y, 12, "SIGNAL CHAIN", bold(DIM));
        let edit = if w >= 90 {
            self.lang.knob_hint()
        } else {
            self.lang.knob_hint_short()
        };
        let ex = (w - pad).saturating_sub(width(edit)).max(pad + 16);
        self.text(ex, line_y, width(edit), edit, DIM);
        self.text(
            pad + 14,
            line_y,
            ex - pad - 16,
            &"─".repeat((ex - pad - 16) as usize),
            KEY,
        );
        let deck_y = line_y + if h >= 32 { 2 } else { 1 };
        let foot_h = if h >= 26 { 3 } else { 1 };
        let bottom = h - if h >= 34 { 3 } else { 1 };
        let note_y = bottom - if h >= 32 { 2 } else { 1 };
        let foot_y = note_y - foot_h - u16::from(h >= 28);
        self.controls(p, s, Rect::new(pad, deck_y, content, foot_y - deck_y - 1));
        self.switches(p, Rect::new(pad, foot_y, content, foot_h));
        self.status(p, note_y, pad);
        self.paint(Rect::new(0, bottom, w, h - bottom), BAR);
        self.legend(
            bottom + (h - bottom) / 2,
            pad,
            &[
                ("X", self.lang.chain()),
                ("L", self.lang.library()),
                ("J", self.lang.practice()),
                ("A", "A/B"),
                ("N", self.lang.match_label()),
                ("H", "DSP"),
                ("S", self.lang.save()),
                ("R", self.lang.record()),
                ("G", self.lang.calibrate()),
                ("↑↓ ←→", self.lang.devices()),
                ("C P", self.lang.channels()),
                ("F", self.lang.compact()),
            ],
        );
    }
}

impl Screen<'_> {
    fn compact_meters(&mut self, p: &Panel, area: Rect) {
        self.meter_area = area;
        let pad = area.x;
        let content = area.width;
        let w = self.buf.area.width;
        for i in 0..2 {
            let (tag, chan, device, key) = route(p, i);
            let row = area.y + i as u16 * 2;
            self.text(pad, row, 3, tag, bold(INK));
            self.button(
                Rect::new(pad + 4, row, width(&chan), 1),
                &chan,
                KEY,
                INK,
                key,
            );
            self.text(pad + 16, row, content - 16, device, DIM);
            let m = &p.deck.meters[i];
            self.level(m, pad, row + 1, content - 12);
            let (val, color) = meter_label(m, i == 1 && p.deck.limiting);
            self.text(w - pad - width(&val), row + 1, 12, &val, color);
        }
    }

    fn compact(&mut self, p: &Panel, s: &Settings, pad: u16) {
        let (w, h) = (self.buf.area.width, self.buf.area.height);
        let content = w - pad * 2;
        self.header(p, s, pad, 1);
        let y = 1 + h.saturating_sub(16) / 2;
        self.presets(p, s, Rect::new(pad, y, content.min(64), 2));
        self.compact_meters(p, Rect::new(pad, y + 3, content, 4));
        let knob_h = if h >= 15 { 3 } else { 2 };
        let top = y + 7 + u16::from(h >= 16);
        self.controls(p, s, Rect::new(pad, top, content, knob_h));
        let foot_y = top + knob_h + u16::from(h >= 15);
        self.switches(p, Rect::new(pad, foot_y, content, 1));
        self.status(p, foot_y + 1, pad);
        if foot_y + 2 < h {
            self.legend(
                foot_y + 2,
                pad,
                &[
                    ("X", self.lang.chain()),
                    ("L", self.lang.library()),
                    ("J", self.lang.practice()),
                    ("A", "A/B"),
                    ("H", "DSP"),
                    ("Tab", self.lang.select()),
                    ("[]", self.lang.adjust()),
                    ("Q", self.lang.quit()),
                    ("+ −", self.lang.volume()),
                    ("F", self.lang.layout()),
                ],
            );
        }
    }

    fn help(&mut self) {
        let w = self.buf.area.width.min(68);
        let h = self.buf.area.height.min(20);
        let x = (self.buf.area.width - w) / 2;
        let y = (self.buf.area.height - h) / 2;
        let rect = Rect::new(x, y, w, h);
        for row in y..y + h {
            for col in x..x + w {
                self.buf[(col, row)].reset();
            }
        }
        self.paint(rect, TILE);
        self.paint(Rect::new(x, y, w, 1), AMBER);
        self.text(
            x + 2,
            y,
            w - 18,
            if w >= 54 {
                self.lang.help_title()
            } else {
                "RIFFLUMEN   Esc"
            },
            bold(BG),
        );
        self.hits.push((self.buf.area, Hit::Key(KeyCode::Esc)));
        let switch = Rect::new(x + w - 15, y, 14, 1);
        self.center(switch, self.lang.language_help(), bold(BG));
        self.hits.push((switch, Hit::Key(KeyCode::F(6))));
        let master = self.lang.master_range(MASTER_LIMIT_DB);
        let rows = [
            ("Space", self.lang.help_monitor()),
            ("1–0  F2–5", self.lang.help_presets()),
            ("X  L  S", self.lang.help_pages()),
            ("J  T  R", self.lang.help_practice()),
            ("U  W  D", self.lang.help_stage()),
            ("Tab  [ ]", self.lang.help_knobs()),
            ("A  N  H", self.lang.help_compare()),
            ("V  F10–12", self.lang.scene_help()),
            ("Ctrl+Z Ctrl+Y", self.lang.help_history()),
            ("Enter", self.lang.help_toggle()),
            ("B  E  M", self.lang.help_states()),
            ("+ -", master.as_str()),
            ("↑↓  ←→", self.lang.help_devices()),
            ("C  P", self.lang.help_channels()),
            ("G  F  Q", self.lang.help_tools()),
            ("?  Esc", self.lang.help_back()),
        ];
        let start = y + 1 + h.saturating_sub(17) / 2;
        for (i, (key, desc)) in rows
            .iter()
            .filter(|(key, _)| {
                h >= 17 || !matches!(*key, "Enter" | "?  Esc" | "Tab  [ ]" | "B  E  M")
            })
            .enumerate()
        {
            self.text(x + 1, start + i as u16, 13, key, bold(AMBER));
            self.text(x + 15, start + i as u16, w - 16, desc, INK);
        }
    }
}

pub(super) fn padding(w: u16) -> u16 {
    if w >= 105 {
        4
    } else if w >= 68 {
        2
    } else {
        1
    }
}

pub(super) fn redraw_meters(buf: &mut Buffer, p: &Panel, area: Rect) {
    for pos in area.positions() {
        buf[pos].reset();
    }
    let mut screen = Screen {
        lang: p.lang,
        buf,
        mono: p.deck.mono,
        hits: Vec::new(),
        meter_area: Rect::default(),
    };
    screen.paint(area, BG);
    if area.height == 4 {
        screen.compact_meters(p, area);
    } else {
        screen.meters(p, area);
    }
}

pub(super) fn draw(buf: &mut Buffer, p: &mut Panel, s: &Settings) -> Rect {
    let a = buf.area;
    let (w, h) = (a.width, a.height);
    let mut screen = Screen {
        lang: p.lang,
        buf,
        mono: p.deck.mono,
        hits: std::mem::take(&mut p.deck.hits),
        meter_area: Rect::default(),
    };
    screen.hits.clear();
    screen.paint(a, BG);
    let pad = padding(w);
    if w < 40 || h < 13 {
        let state = if !p.session.is_monitoring() {
            "STOP"
        } else if p.session.muted() {
            "MUTE"
        } else {
            "LIVE"
        };
        screen.text(0, 0, w, &p.lang.tiny_title(state), bold(AMBER));
        screen.text(0, 1, w, p.lang.resize(), INK);
    } else if p.deck.recovering {
        let left = (w - w.min(62)) / 2 + 1;
        let top = (h - 11) / 2;
        let span = w - 2 * left;
        screen.text(left, top, span, "RIFFLUMEN    F6  EN  中文", bold(AMBER));
        screen.text(left, top + 2, span, p.lang.recovery_title(), bold(INK));
        screen.text(left, top + 3, span, p.lang.recovery_note(), DIM);
        for (dy, label, color) in [
            (5, p.lang.recover_choice(), JADE),
            (7, p.lang.discard_choice(), AMBER),
            (9, p.lang.defer_choice(), BLUE),
        ] {
            screen.paint(Rect::new(left, top + dy, span, 1), TILE);
            screen.text(left + 1, top + dy, span - 1, label, bold(color));
        }
        screen.text(left, top + 11, span, &p.message, RED);
    } else if p.deck.help {
        screen.help();
    } else if p.tools.page == Page::Chain {
        screen.chain(p, s, pad);
    } else if p.tools.page != Page::Board {
        screen.workbench(p, s, pad);
    } else if p.deck.compact || w < 68 || h < 22 {
        screen.compact(p, s, pad);
    } else {
        screen.board(p, s, pad);
    }
    p.deck.hits = screen.hits;
    screen.meter_area
}
