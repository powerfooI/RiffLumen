use super::*;
use crate::tui::workbench::Tools;
use rifflumen::{
    editor::AssetTarget,
    library::{Category, Entry},
    preset::{Kind, LANES},
};

// Keep the caret and the most recent input visible on narrow terminals.
fn input_text(value: &str, cells: u16) -> String {
    let text = format!("{value}▏");
    if width(&text) <= cells {
        return text;
    }
    let mut start = text.len();
    let mut used = 1; // Leading ellipsis.
    for (index, ch) in text.char_indices().rev() {
        used += unicode_width::UnicodeWidthChar::width(ch).unwrap_or(0);
        if used > usize::from(cells) {
            break;
        }
        start = index;
    }
    format!("…{}", &text[start..])
}

fn window(index: usize, count: usize, rows: usize) -> std::ops::Range<usize> {
    let start = index
        .saturating_sub(rows / 2)
        .min(count.saturating_sub(rows));
    start..count.min(start + rows)
}

impl Screen<'_> {
    pub(super) fn workbench(&mut self, p: &Panel, s: &Settings, pad: u16) {
        let t = &p.tools;
        let (w, h) = (self.buf.area.width, self.buf.area.height);
        let bar = if h >= 30 { 3 } else { 1 };
        self.header(p, s, pad, bar);
        let x = pad;
        let y = bar + u16::from(h >= 22);
        let width = w - 2 * pad;
        let area = Rect::new(x, y + 2, width, h - y - 5);
        let title = match t.page {
            Page::Library => self.lang.library_title(),
            Page::Add => self.lang.add_title(),
            Page::Save => self.lang.save_title(),
            Page::Calibrate => self.lang.gain_title(),
            Page::Jam => self.lang.jam_title(),
            Page::Routing => self.lang.routing_title(),
            Page::Setlist => self.lang.list_title(),
            Page::Looper => self.lang.loop_title(),
            Page::Compare => self.lang.compare_title(),
            Page::Performance => self.lang.perf_title(),
            Page::Scenes => self.lang.scenes_title(),
            Page::Board | Page::Chain => return,
        };
        self.text(x, y, width, title, bold(AMBER));
        if width > 54 {
            self.text(
                x + 32,
                y,
                width - 32,
                &format!(
                    "{}    ·    {} FX    ·    MASTER {:+} dB",
                    p.session.board().name,
                    p.session.board().pedals().count(),
                    p.session.db
                ),
                DIM,
            );
        }
        let (help, detail) = match t.page {
            Page::Setlist => {
                let list = &t.shelf.setlist;
                if list.is_empty() {
                    self.text(x, area.y, width, self.lang.list_empty(), DIM);
                }
                for (row, i) in window(t.song, list.len(), area.height as usize).enumerate() {
                    let rig = &list[i];
                    let active = if rig == p.session.board() { "●" } else { " " };
                    let title = format!(
                        "{:02}  {active}  {:22}    {:02} FX    {:+} dB",
                        i + 1,
                        rig.name,
                        rig.pedals().count(),
                        rig.level_db
                    );
                    self.item(area, row, i, i == t.song, &title);
                }
                (self.lang.list_keys(), self.lang.list_hint())
            }
            Page::Routing => {
                let l = self.lang;
                let board = p.session.board();
                let r = board.routing;
                let mut controls = area;
                if width >= 72 && area.height >= 13 {
                    controls.width = 38;
                    let col = x + 40;
                    let w = width - 40;
                    let [a, b, post] = &board.lanes;
                    let (shared, a) = a.split_at(if b.is_empty() {
                        0
                    } else {
                        (r.prefix as usize).min(a.len())
                    });
                    let bands = r.hz > 0 && !b.is_empty();
                    for (offset, label, units, tint) in [
                        (0, "IN  →  PRE", shared, AMBER),
                        (3, if bands { "┌  A   ·   LOW" } else { "┌  A" }, a, JADE),
                        (
                            6,
                            if bands {
                                "└  B   ·   HIGH"
                            } else {
                                "└  B"
                            },
                            b.as_slice(),
                            LILAC,
                        ),
                        (9, "POST  →  OUT", post.as_slice(), BLUE),
                    ] {
                        let top = area.y + offset;
                        self.paint(Rect::new(col, top, w, 3), BAR);
                        self.text(col + 2, top, w - 4, label, bold(tint));
                        let names = units
                            .iter()
                            .map(|fx| {
                                if fx.enabled {
                                    fx.kind.name().to_owned()
                                } else {
                                    format!("({})", fx.kind.name())
                                }
                            })
                            .collect::<Vec<_>>()
                            .join(" → ");
                        self.text(
                            col + 2,
                            top + 1,
                            w - 4,
                            if names.is_empty() { "—" } else { &names },
                            INK,
                        );
                    }
                }
                let mut rows = vec![
                    (
                        l.route_prefix(),
                        format!(
                            "{} / {}",
                            (r.prefix as usize).min(board.lanes[0].len()),
                            board.lanes[0].len()
                        ),
                    ),
                    (
                        l.route_split(),
                        if r.hz == 0 {
                            l.route_full().into()
                        } else {
                            format!("{} Hz", r.hz)
                        },
                    ),
                    (
                        l.route_mix(),
                        format!("A {}%   B {}%", 100 - board.blend, board.blend),
                    ),
                ];
                for b in r.branches {
                    rows.extend([
                        (l.route_level(), format!("{:+} dB", b.db)),
                        (l.route_pan(), format!("{:+}", b.pan)),
                        (l.route_delay(), format!("{} smp", b.delay)),
                        (
                            l.route_phase(),
                            if b.invert {
                                l.route_invert()
                            } else {
                                l.route_normal()
                            }
                            .into(),
                        ),
                    ]);
                }
                debug_assert_eq!(rows.len(), crate::tui::stage::ROUTE_ROWS);
                for (row, i) in window(t.route_cursor, rows.len(), area.height as usize).enumerate()
                {
                    let (name, value) = &rows[i];
                    let bus = match i {
                        0..=2 => "IN",
                        3..=6 => " A",
                        _ => " B",
                    };
                    let gap = 15usize.saturating_sub(super::width(name) as usize);
                    let extra = if area.height >= 14 {
                        usize::from(i >= 3) + usize::from(i >= 7)
                    } else {
                        0
                    };
                    self.item(
                        controls,
                        row + extra,
                        i,
                        t.route_cursor == i,
                        &format!("{bus}   {name}{:gap$}{value}", ""),
                    );
                }
                (
                    l.route_keys(),
                    if board.lanes[1].is_empty() {
                        l.route_empty()
                    } else {
                        l.route_hint()
                    },
                )
            }
            Page::Scenes => {
                self.scenes(p, area);
                let keys = if super::width(self.lang.scene_keys()) <= width {
                    self.lang.scene_keys()
                } else {
                    self.lang.scene_short()
                };
                let (hint, compact) = if p.session.board().scenes.iter().all(Option::is_none) {
                    (self.lang.scene_new(), self.lang.scene_start())
                } else {
                    (self.lang.scene_hint(), self.lang.scene_mini())
                };
                (
                    keys,
                    if super::width(hint) <= width {
                        hint
                    } else {
                        compact
                    },
                )
            }
            Page::Compare => {
                self.compare(p, area);
                if width >= super::width(self.lang.compare_keys()) {
                    (self.lang.compare_keys(), self.lang.compare_tip())
                } else {
                    (self.lang.compare_short(), self.lang.compare_tip_short())
                }
            }
            Page::Performance => {
                self.performance(p, area);
                (
                    self.lang.perf_keys(),
                    if p.deck.limiting {
                        self.lang.limit_warn()
                    } else if p.session.monitor.is_none() {
                        self.lang.perf_idle()
                    } else if width < super::width(self.lang.perf_detail()) {
                        self.lang.perf_short()
                    } else {
                        self.lang.perf_detail()
                    },
                )
            }
            Page::Add => {
                for (row, i) in window(t.index, Kind::ALL.len(), area.height as usize).enumerate() {
                    let kind = Kind::ALL[i];
                    let meta = kind
                        .parameters()
                        .iter()
                        .map(|p| p.name)
                        .collect::<Vec<_>>()
                        .join("    ");
                    self.item(
                        area,
                        row,
                        i,
                        i == t.index,
                        &format!("{:02}   {:18}  {meta}", i + 1, kind.name()),
                    );
                }
                (self.lang.add_keys(), self.lang.add_detail())
            }
            Page::Library => {
                self.library(t, s, area);
                if t.query.is_some() {
                    (self.lang.search_keys(), self.lang.search_detail())
                } else {
                    (self.lang.library_keys(), self.lang.library_detail())
                }
            }
            Page::Calibrate => {
                let report = p
                    .session
                    .monitor
                    .as_ref()
                    .and_then(|m| m.controls().calibration.report());
                if let Some(r) = report {
                    let fmt = |v: Option<i16>| v.map_or("—".to_owned(), |v| format!("{v:+} dB"));
                    self.text(
                        x,
                        area.y,
                        width,
                        &format!("IN    {:.1} dBFS peak", r.dry_peak),
                        bold(BLUE),
                    );
                    self.text(
                        x,
                        area.y + 1,
                        width,
                        &self
                            .lang
                            .cal_input(p.session.board().input_db, fmt(r.input_db())),
                        INK,
                    );
                    self.text(
                        x,
                        area.y + 3,
                        width,
                        &format!("FX    {:.1} dBFS peak   {:.1} RMS", r.wet_peak, r.wet_rms),
                        bold(JADE),
                    );
                    self.text(
                        x,
                        area.y + 4,
                        width,
                        &self.lang.cal_level(
                            p.session.board().level_db,
                            fmt(r.level_db(p.session.board().level_db)),
                        ),
                        INK,
                    );
                } else {
                    self.text(x, area.y + 1, width, self.lang.play_normally(), bold(JADE));
                    self.level(&p.deck.meters[0], x, area.y + 3, width);
                }
                (self.lang.gain_keys(), self.lang.gain_detail())
            }
            Page::Save => {
                let destination = if t.slot == 0 {
                    self.lang.local_library().into()
                } else {
                    self.lang.user_slot(t.slot)
                };
                self.text(
                    x,
                    area.y,
                    width,
                    &format!("Tab   ‹  {destination}  ›"),
                    bold(JADE),
                );
                self.paint(Rect::new(x, area.y + 1, width, 3), TILE);
                self.text(
                    x + 2,
                    area.y + 2,
                    width - 4,
                    &input_text(&t.name, width - 4),
                    bold(INK),
                );
                self.text(
                    x,
                    area.y + 5,
                    width,
                    &s.home
                        .join(if t.slot == 0 { "presets" } else { "plugin" })
                        .display()
                        .to_string(),
                    DIM,
                );
                (
                    self.lang.save_keys(),
                    if t.confirm {
                        self.lang.overwrite()
                    } else {
                        self.lang.name_hint()
                    },
                )
            }
            Page::Looper => {
                self.looper(p, area);
                if width >= 78 {
                    (self.lang.loop_keys(), self.lang.loop_hint())
                } else {
                    (self.lang.loop_short(), self.lang.loop_tip())
                }
            }
            Page::Jam => {
                self.practice(p, area);
                (self.lang.jam_keys(), self.lang.jam_detail())
            }
            Page::Board | Page::Chain => return,
        };
        let fit = |label, short| {
            if super::width(label) <= width {
                label
            } else {
                short
            }
        };
        let (help, detail) = match t.page {
            Page::Routing => (
                fit(help, self.lang.route_short()),
                fit(detail, self.lang.route_tip()),
            ),
            Page::Setlist => (
                fit(help, self.lang.list_short()),
                fit(detail, self.lang.list_tip()),
            ),
            Page::Library if t.query.is_none() => (
                fit(help, self.lang.library_narrow()),
                fit(detail, self.lang.library_tip()),
            ),
            Page::Save => (
                fit(help, self.lang.save_narrow()),
                fit(detail, self.lang.name_narrow()),
            ),
            Page::Calibrate => (
                fit(help, self.lang.gain_narrow()),
                fit(detail, self.lang.gain_tip()),
            ),
            Page::Jam => (
                fit(help, self.lang.jam_narrow()),
                fit(detail, self.lang.jam_tip()),
            ),
            _ => (help, detail),
        };
        let detail = if t.page == Page::Library && t.category <= 2 && t.query.is_none() {
            self.lang.shelf_detail()
        } else {
            detail
        };
        if p.message.is_empty() {
            self.text(
                x,
                h - 3,
                width,
                detail,
                if (t.confirm && t.page == Page::Save)
                    || (t.page == Page::Performance && p.deck.limiting)
                {
                    RED
                } else {
                    DIM
                },
            );
        } else {
            self.text(x, h - 3, width, &p.message, AMBER);
        }
        self.paint(Rect::new(0, h - 2, w, 2), BAR);
        self.text(x, h - 1, width, help, bold(INK));
    }

    fn item(&mut self, area: Rect, row: usize, i: usize, selected: bool, title: &str) {
        let y = area.y + row as u16;
        let w = area.width;
        self.hits.push((Rect::new(area.x, y, w, 1), Hit::Row(i)));
        if selected {
            self.paint(Rect::new(area.x, y, w, 1), TILE);
            self.text(area.x, y, 2, "▸", bold(AMBER));
        }
        self.text(
            area.x + 2,
            y,
            w - 2,
            title,
            if selected {
                bold(AMBER)
            } else {
                Style::new().fg(INK)
            },
        );
    }

    fn library(&mut self, t: &Tools, s: &Settings, area: Rect) {
        let folder = Category::ALL[t.category].folder();
        let Rect {
            x,
            y,
            width: w,
            height: h,
        } = area;
        let dir = s.home.join(folder);
        let tabs = if w < 58 {
            ["PRE", "NAM", "IR", "JAM", "REC"]
        } else {
            ["PRESETS", "NAM", "IR", "TRACKS", "TAKES"]
        };
        for (i, label) in tabs.iter().enumerate() {
            let slot = Rect::new(x + w / 5 * i as u16, y, w / 5 - 1, 1);
            self.hits.push((slot, Hit::Category(i)));
            let selected = i == t.category;
            self.paint(slot, if selected { KEY } else { BAR });
            self.center(slot, label, bold(if selected { JADE } else { DIM }));
        }
        let destination = match t.asset_target {
            AssetTarget::Auto => LANES[t.lane].to_owned(),
            AssetTarget::Insert(i) => self.lang.insert_at(LANES[t.lane], i + 1),
            AssetTarget::Replace(i) => self.lang.replace_at(LANES[t.lane], i + 1),
        };
        if let Some(q) = &t.query {
            self.text(
                x,
                y + 1,
                w,
                &input_text(
                    &format!(
                        "{destination}  ·  {}     / {q}",
                        self.lang.results(t.catalog.len())
                    ),
                    w,
                ),
                JADE,
            );
        } else if t.category == 0 {
            self.text(
                x,
                y + 1,
                w,
                &format!(
                    "{}    ·    / {}",
                    self.lang.results(t.catalog.len()),
                    self.lang.search_label()
                ),
                DIM,
            );
        } else {
            self.text(
                x,
                y + 1,
                w,
                &format!(
                    "{destination}  ·  {}   {}",
                    self.lang.results(t.catalog.len()),
                    dir.display()
                ),
                DIM,
            );
        }
        let collections = t.category <= 2;
        if collections {
            let labels = [
                self.lang.shelf_all(),
                self.lang.shelf_fav(),
                self.lang.shelf_recent(),
            ];
            for (i, label) in labels.iter().enumerate() {
                let item = Rect::new(x + i as u16 * (w / 3), y + 2, w / 3 - 1, 1);
                let selected = t.shelf.filter == i;
                self.paint(item, if selected { AMBER } else { TILE });
                self.center(item, label, bold(if selected { BG } else { DIM }));
                self.hits.push((item, Hit::Collection(i)));
            }
        }
        if t.catalog.is_empty() {
            self.text(
                x,
                y + 3,
                w,
                if t.query.is_some() {
                    self.lang.no_results()
                } else if collections && t.shelf.filter == 1 {
                    self.lang.no_favorites()
                } else if collections && t.shelf.filter == 2 {
                    self.lang.no_recent()
                } else {
                    self.lang.empty_dir()
                },
                INK,
            );
        }
        let offset = if collections && h >= 12 { 4 } else { 3 };
        let list = Rect::new(x, y + offset, w, h - offset);
        for (row, i) in window(t.index, t.catalog.len(), list.height as usize).enumerate() {
            let mut line = list;
            if collections {
                let star = Rect::new(x, list.y + row as u16, 3, 1);
                let marked = t
                    .catalog
                    .get(i)
                    .is_some_and(|entry| t.shelf.favorites.contains(entry));
                self.paint(star, if i == t.index { KEY } else { BAR });
                self.center(
                    star,
                    if marked { "★" } else { "☆" },
                    bold(if marked { AMBER } else { DIM }),
                );
                self.hits.push((star, Hit::Favorite(i)));
                line.x += 3;
                line.width -= 3;
            }
            match t.catalog.get(i) {
                Some(Entry::File(path)) => {
                    let display = path.strip_prefix(&dir).unwrap_or(path).to_string_lossy();
                    self.item(line, row, i, i == t.index, &display);
                }
                Some(&Entry::Factory(index)) => {
                    let name = FACTORY[index];
                    let descriptions = [
                        self.lang.clean(),
                        self.lang.crunch(),
                        self.lang.lead(),
                        self.lang.space_preset(),
                        self.lang.strike(),
                        self.lang.bass(),
                        self.lang.glass(),
                        self.lang.heavy(),
                        self.lang.swell(),
                        self.lang.dual(),
                    ];
                    let title = format!(
                        "{}    {:10}   {}",
                        (index + 1) % 10,
                        name,
                        descriptions[index]
                    );
                    self.item(line, row, i, i == t.index, &title);
                }
                None => break,
            }
        }
    }
    fn practice(&mut self, p: &Panel, area: Rect) {
        let t = &p.session.transport;
        let Rect {
            x,
            y,
            width: w,
            height: h,
        } = area;
        let player = p.session.monitor.as_ref().map(|m| &m.practice);
        let note = if t.mix.tuner && player.is_some() {
            p.tools.note
        } else {
            None
        };
        let line = if let Some(n) = note {
            format!("{}   {:.1} Hz   {:+.1} cents", n.name(), n.hz, n.cents)
        } else if t.mix.tuner && player.is_some() {
            self.lang.tune_note().into()
        } else if t.mix.tuner {
            self.lang.tuner_stopped().into()
        } else {
            self.lang.tuner_off().into()
        };
        self.text(
            x,
            y,
            w,
            &line,
            bold(if note.is_some_and(|n| n.cents.abs() < 4.) {
                JADE
            } else {
                AMBER
            }),
        );
        let spaced = h >= 12;
        if spaced {
            self.text(x, y + 1, w, &"─".repeat(w as usize), RAIL);
            self.text(x + w / 2, y + 1, 1, "│", INK);
            if let Some(n) = note {
                let pos = (w / 2) as f32 + n.cents.clamp(-50., 50.) * 0.01 * (w - 2) as f32;
                self.text(x + pos as u16, y + 1, 1, "◆", bold(JADE));
            }
        }
        let controls = if spaced && w >= 64 {
            let side = Rect::new(x + 27, y + 3, w - 27, 6);
            self.beats(t, side, player.map_or(0, |p| p.beat()));
            24
        } else {
            w
        };
        let rows = [
            format!("TEMPO      {} BPM", t.mix.bpm),
            format!("METER      {} / 4", t.mix.beats),
            format!("CLICK      {} %", t.mix.click),
            format!("TRACK      {} %", t.mix.track),
            format!("SPEED      {} %", t.mix.speed),
            format!("KEY        {:+} st", t.key),
        ];
        let top = y + if spaced { 3 } else { 1 };
        let height = if spaced { 6 } else { (h - 3) as usize };
        for (row, i) in window(p.tools.jam, rows.len(), height).enumerate() {
            self.item(
                Rect::new(x, top, controls, 6),
                row,
                i,
                i == p.tools.jam,
                &rows[i],
            );
        }
        let pos = player.map_or(0., |v| v.position());
        if h >= 16 {
            let timeline = Rect::new(x, y + 10, w, (h - 13).min(12));
            self.waveform(t, timeline, pos);
        }
        let state = if player.is_some_and(|p| p.playing()) {
            "▶"
        } else {
            "■"
        };
        let repeat = if t.mix.repeat { "  ↻" } else { "" };
        let mode = if t.reamp() { "REAMP" } else { "TRACK" };
        self.text(
            x,
            y + h - 2,
            w,
            &format!(
                "{state} {mode}   {:.1} / {:.1} s{repeat}   A {:.1}   B {:.1}",
                pos,
                t.duration(),
                t.a,
                t.b
            ),
            bold(BLUE),
        );
        let caption = t
            .path()
            .map_or_else(|| self.lang.select_track().into(), |path| label(Some(path)));
        self.text(
            x,
            y + h - 1,
            w,
            if t.decoding() {
                self.lang.decoding()
            } else {
                &caption
            },
            DIM,
        );
    }

    fn beats(&mut self, t: &rifflumen::session::Transport, area: Rect, beat: u8) {
        let Rect { x, y, width: w, .. } = area;
        let beats = u16::from(t.mix.beats.clamp(1, 16));
        let on = t.mix.click > 0;
        self.text(
            x,
            y,
            w,
            if on { "K  CLICK ON" } else { "K  CLICK OFF" },
            bold(if on { JADE } else { DIM }),
        );
        self.text(x + w - 12, y, 12, "H  TAP TEMPO", DIM);
        for i in 0..beats {
            let left = w * i / beats;
            let width = w * (i + 1) / beats - left;
            let tile = Rect::new(x + left, y + 1, width - u16::from(width > 2), 3);
            let active = u16::from(beat) == i + 1;
            let color = if i == 0 { AMBER } else { JADE };
            self.button(
                tile,
                &(i + 1).to_string(),
                if active { color } else { TILE },
                if active {
                    BG
                } else if on {
                    color
                } else {
                    DIM
                },
                'k',
            );
        }
        let hint = if t.audio().is_some() {
            self.lang.mark_region()
        } else {
            self.lang.load_record()
        };
        self.text(x, y + 5, w, hint, INK);
    }

    fn waveform(&mut self, t: &rifflumen::session::Transport, area: Rect, pos: f32) {
        let Some(track) = t.audio() else {
            self.paint(area, BAR);
            self.center(
                area,
                if t.decoding() {
                    self.lang.decoding()
                } else {
                    self.lang.track_hint()
                },
                DIM,
            );
            self.hits.push((area, Hit::Key(KeyCode::Char('l'))));
            return;
        };
        self.hits.push((area, Hit::Timeline));
        let peaks = track.waveform();
        let scale = peaks.iter().copied().fold(1e-9_f32, f32::max);
        let w = area.width as usize;
        let column = |sec: f32| ((sec / track.duration() * w as f32) as usize).min(w - 1);
        let (cursor, a, b) = (column(pos), column(t.a), column(t.b));
        let bars = [' ', '▁', '▂', '▃', '▄', '▅', '▆', '▇', '█'];
        let h = area.height - 1;
        self.paint(area, BAR);
        for i in 0..w {
            let x = area.x + i as u16;
            let start = i * peaks.len() / w;
            let end = ((i + 1) * peaks.len() / w).max(start + 1);
            let peak = peaks[start..end].iter().copied().fold(0_f32, f32::max);
            let units = ((peak / scale) * f32::from(h) * 8.).round() as u16;
            let color = if i < cursor {
                JADE
            } else if t.b > t.a && (a..=b).contains(&i) {
                LILAC
            } else {
                BLUE
            };
            for row in 0..h {
                let level = units.saturating_sub(row * 8).min(8) as usize;
                let (glyph, tint) = if i == cursor {
                    ('│', AMBER)
                } else if level != 0 {
                    (bars[level], color)
                } else if row == 0 {
                    ('─', RAIL)
                } else {
                    continue;
                };
                self.buf[(x, area.y + h - row)].set_char(glyph).set_fg(tint);
            }
        }
        self.text(area.x + cursor as u16, area.y, 1, "▼", AMBER);
        if t.a > 0. || t.b > 0. {
            self.text(area.x + a as u16, area.y, 1, "A", bold(LILAC));
        }
        if t.b > t.a {
            self.text(area.x + b as u16, area.y, 1, "B", bold(LILAC));
        }
    }
}
