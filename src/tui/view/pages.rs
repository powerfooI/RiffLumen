use super::*;
use rifflumen::{
    editor::{Bus, RouteControl},
    preset::Kind,
};

// Keep the caret and the most recent input visible on narrow terminals.
pub(super) fn input_text(value: &str, cells: u16) -> String {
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

pub(super) fn window(index: usize, count: usize, rows: usize) -> std::ops::Range<usize> {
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
                    p.session.master_db()
                ),
                DIM,
            );
        }
        let (help, detail) = match t.page {
            Page::Setlist => {
                let list = t.shelf.setlist();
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
                        board.shared_slots()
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
                let rows = RouteControl::ALL;
                for (row, i) in window(t.route_cursor, rows.len(), area.height as usize).enumerate()
                {
                    let control = rows[i];
                    let (name, value) = match control {
                        RouteControl::Shared => (
                            l.route_prefix(),
                            format!("{} / {}", board.shared_slots(), board.lanes[0].len()),
                        ),
                        RouteControl::Crossover => (
                            l.route_split(),
                            if r.hz == 0 {
                                l.route_full().into()
                            } else {
                                format!("{} Hz", r.hz)
                            },
                        ),
                        RouteControl::Blend => (
                            l.route_mix(),
                            format!("A {}%   B {}%", 100 - board.blend, board.blend),
                        ),
                        RouteControl::Level(b) => (
                            l.route_level(),
                            format!("{:+} dB", r.branches[b as usize].db),
                        ),
                        RouteControl::Pan(b) => {
                            (l.route_pan(), format!("{:+}", r.branches[b as usize].pan))
                        }
                        RouteControl::Delay(b) => (
                            l.route_delay(),
                            format!("{} smp", r.branches[b as usize].delay),
                        ),
                        RouteControl::Phase(b) => (
                            l.route_phase(),
                            if r.branches[b as usize].invert {
                                l.route_invert()
                            } else {
                                l.route_normal()
                            }
                            .into(),
                        ),
                    };
                    let (bus, group) = match control.bus() {
                        None => ("IN", 0),
                        Some(Bus::A) => (" A", 1),
                        Some(Bus::B) => (" B", 2),
                    };
                    let gap = 15usize.saturating_sub(super::width(name) as usize);
                    let extra = if area.height >= 14 { group } else { 0 };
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
                    } else if !p.session.is_monitoring() {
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
                let report = p.session.calibration_report();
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
                let destination = if t.save.slot == 0 {
                    self.lang.local_library().into()
                } else {
                    self.lang.user_slot(t.save.slot)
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
                    &input_text(&t.save.name, width - 4),
                    bold(INK),
                );
                self.text(
                    x,
                    area.y + 5,
                    width,
                    &s.home
                        .join(if t.save.slot == 0 {
                            "presets"
                        } else {
                            "plugin"
                        })
                        .display()
                        .to_string(),
                    DIM,
                );
                (
                    self.lang.save_keys(),
                    if t.save.confirm {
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
                if (t.save.confirm && t.page == Page::Save)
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

    pub(super) fn item(&mut self, area: Rect, row: usize, i: usize, selected: bool, title: &str) {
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
}
