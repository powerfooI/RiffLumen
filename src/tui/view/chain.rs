//! The two rows join before POST. A hit region represents a pedal or the
//! empty tail of a lane. The drawing and the mouse use the same coordinates.
mod inspector;
use super::*;
use crate::tui::{chain::Source, workbench::Tools};
use rifflumen::{
    editor::Slot,
    preset::{
        Kind::{self, *},
        Pedal, Preset, LANES, MAX_PEDALS,
    },
};

const ROSE: Color = Color::Rgb(255, 142, 161);
type Group = (
    &'static str,
    fn(Language) -> &'static str,
    Color,
    &'static [Kind],
);
const BANK: &[Group] = &[
    (
        "DYN",
        Language::dynamics,
        JADE,
        &[Gate, CustomGate, Compressor, Limiter, Volume, Swell],
    ),
    (
        "DRV",
        Language::drives,
        AMBER,
        &[GreenDrive, Overdrive, Distortion, Gain, Pan],
    ),
    (
        "AMP",
        Language::amps,
        AMBER,
        &[Brit2204, Crunch, Strike, Nam, Stack, Speaker],
    ),
    ("EQ", Language::tone, BLUE, &[V30, Ir, Tilt, Eq, Peak, Peq]),
    (
        "MOD",
        Language::modulation,
        LILAC,
        &[MagicWah, Wah, Chorus, Flanger, Phaser, Sweep],
    ),
    (
        "DLY",
        Language::delays,
        ROSE,
        &[DualDelay, Delay, Tape, Echo, Doubler, StereoDelay],
    ),
    (
        "FX",
        Language::effects,
        JADE,
        &[Concert, Reverb, Tremolo, Pitch, Voices],
    ),
];

fn group(kind: Kind) -> (&'static str, Color) {
    BANK.iter()
        .find(|g| g.3.contains(&kind))
        .map_or(("FX", INK), |g| (g.0, g.2))
}

fn name(kind: Kind, w: u16) -> &'static str {
    if kind.name().len() <= w as usize {
        return kind.name();
    }
    match kind {
        CustomGate => "C.Gt",
        MagicWah if w < 5 => "MWah",
        MagicWah => "M.Wah",
        GreenDrive => "808",
        Brit2204 => "2204",
        Stack => "Head",
        Speaker => "Spkr",
        StereoDelay => "S.Dl",
        Swell => "Swll",
        Sweep => "VCF",
        Voices => "Harm",
        V30 => "V30",
        Volume => "Vol",
        DualDelay => "Dual",
        Concert => "Hall",
        Gate => "Gate",
        Compressor => "Comp",
        Limiter => "Lim",
        Overdrive => "OD",
        Distortion => "Dist",
        Crunch => "Amp",
        Strike if w < 5 => "800",
        Strike => "UK800",
        Ir => "Cab",
        Eq => "3 EQ",
        Peq => "PEQ4",
        Peak => "P-EQ",
        Chorus => "Cho",
        Flanger => "Flng",
        Phaser => "Phas",
        Tremolo => "Trem",
        Pitch if w < 5 => "PSh",
        Pitch => "Pitch",
        Doubler => "Dblr",
        Echo => "Echo",
        Delay => "Dly",
        Tape => "Tape",
        _ => kind.name(),
    }
}

fn tint(c: Color) -> Color {
    match c {
        Color::Rgb(r, g, b) => Color::Rgb(15 + r / 8, 18 + g / 8, 23 + b / 8),
        _ => TILE,
    }
}

impl Screen<'_> {
    pub(super) fn chain(&mut self, p: &mut Panel, s: &Settings, pad: u16) {
        let (w, h) = (self.buf.area.width - 2 * pad, self.buf.area.height);
        let bar = if h >= 36 { 3 } else { 1 };
        self.header(p, s, pad, bar);
        let title = bar + u16::from(h >= 26);
        let preset = p.session.board();
        let t = &mut p.tools;
        let tag = if w >= 70 {
            self.lang.chain_title()
        } else {
            self.lang.chain_short()
        };
        self.text(pad, title, w, tag, bold(AMBER));
        let start = pad + width(tag) + 3;
        let right = pad + w;
        let dirty = if p.session.dirty() { " *" } else { "" };
        let description = format!(
            "{}{dirty}   |   {} / {MAX_PEDALS} FX",
            preset.name,
            preset.pedals().count()
        );
        let room = right - start - 18;
        if width(&description) > room {
            self.text(start, title, room, &format!("{}{dirty}", preset.name), INK);
        } else {
            self.text(start, title, room, &description, INK);
        }
        self.button(
            Rect::new(right - 17, title, 8, 1),
            self.lang.save_button(),
            TILE,
            JADE,
            's',
        );
        let back = Rect::new(right - 8, title, 8, 1);
        self.paint(back, TILE);
        self.center(back, self.lang.back_button(), bold(INK));
        self.hits.push((back, Hit::Key(KeyCode::Esc)));

        let top = title + 1 + u16::from(h >= 21);
        let rows = match h {
            0..=18 => 1,
            19..=23 => 2,
            _ => 3,
        };
        let gutter = u16::from(matches!(h, 16..=18 | 21..=23 | 26..));
        let graph = Rect::new(pad, top, w, 3 * rows + 2 * gutter);
        self.routes(preset, t, graph, rows, gutter);
        let footer = if h < 19 { h - 1 } else { h - 2 };
        let pitch = if h >= 40 { 2 } else { 1 };
        let groups_y = footer - 6 * pitch - u16::from(h > 13);
        let bank_y = groups_y - u16::from(h >= 18 && groups_y > graph.bottom() + 1);
        let inspector = Rect::new(pad, graph.bottom(), w, bank_y - graph.bottom());
        self.inspector(preset, t, inspector);
        if groups_y > bank_y {
            self.text(pad, bank_y, 15, self.lang.bank_title(), bold(INK));
            self.text(
                pad + 17,
                bank_y,
                w - 17,
                if w > 74 {
                    self.lang.bank_hint()
                } else {
                    self.lang.bank_short()
                },
                DIM,
            );
        }
        self.bank(t, Rect::new(pad, groups_y, w, footer - groups_y), pitch);
        self.paint(Rect::new(0, footer, self.buf.area.width, h - footer), BAR);
        if let Some(drag) = t.chain.drag.filter(|d| d.moved) {
            let dest = if let Some(slot) = drag.destination() {
                self.lang.drop_target(LANES[slot.lane], slot.index + 1)
            } else {
                self.lang.drag_hint().into()
            };
            self.text(
                pad,
                footer,
                w,
                &format!("{}   →   {dest}", drag.kind(preset).map_or("", Kind::name)),
                bold(AMBER),
            );
            if h - footer > 1 {
                self.text(pad, footer + 1, w, self.lang.drop_hint(), INK);
            }
        } else {
            if h - footer > 1 {
                let shortcuts = if w >= 86 {
                    self.lang.chain_keys()
                } else if w >= 63 {
                    self.lang.chain_keys_mid()
                } else {
                    self.lang.chain_keys_short()
                };
                self.text(pad, footer, w, shortcuts, INK);
                let (undo, redo) = p.session.history();
                let history = self.lang.history(undo, redo);
                if w >= width(shortcuts) + width(&history) + 2 {
                    self.text(
                        right - width(&history),
                        footer,
                        width(&history),
                        &history,
                        JADE,
                    );
                }
            }
            if p.message.is_empty() {
                self.text(
                    pad,
                    h - 1,
                    w,
                    if t.row
                        .checked_sub(1)
                        .and_then(|i| preset.lanes[t.lane].get(i))
                        .is_some_and(|fx| fx.cc(t.param).is_some())
                    {
                        self.lang.cc_range()
                    } else if w >= 71 {
                        self.lang.edit_keys()
                    } else if w >= 55 {
                        self.lang.edit_keys_mid()
                    } else {
                        self.lang.edit_keys_short()
                    },
                    DIM,
                );
            } else {
                self.text(pad, h - 1, w, &p.message, bold(AMBER));
            }
        }
    }

    fn routes(&mut self, board: &Preset, t: &mut Tools, area: Rect, rows: u16, gutter: u16) {
        let x = area.x;
        let wide = area.width >= 65;
        let left = if wide { 12 } else { 5 };
        let right = if wide { 7 } else { 2 };
        let span = area.width - left - right;
        let columns = (span / 14).clamp(3, 10);
        let a = area.y + rows / 2;
        let b = a + rows + gutter;
        let merge = area.right() - 5;
        let mid = (a + b) / 2;
        if wide {
            for (col, top, joint, end) in [(x + 3, "┌", "┤", "└"), (merge, "┐", "├", "┘")]
            {
                for y in a..=b {
                    self.text(
                        col,
                        y,
                        1,
                        if y == a {
                            top
                        } else if y == b {
                            end
                        } else if y == mid {
                            joint
                        } else {
                            "│"
                        },
                        RAIL,
                    );
                }
            }
            self.text(x, mid, 3, "IN─", DIM);
            self.text(merge + 1, mid, 4, "─MIX", DIM);
            self.text(x, area.bottom() - rows + rows / 2, 4, "MIX─", DIM);
            self.text(merge, area.bottom() - rows + rows / 2, 5, "──OUT", DIM);
        }
        for (lane, path) in board.lanes.iter().enumerate() {
            let y = area.y + lane as u16 * (rows + gutter);
            let active = t.lane == lane;
            let tag = Rect::new(
                x + if wide { 4 } else { 0 },
                y,
                left - if wide { 5 } else { 1 },
                rows,
            );
            let label = if wide && lane < 2 {
                let shares = if board.lanes[1].is_empty() {
                    [100, 0]
                } else {
                    [100 - board.blend, board.blend]
                };
                format!("{} {}%", LANES[lane], shares[lane])
            } else {
                LANES[lane].to_owned()
            };
            self.paint(tag, if active { KEY } else { BAR });
            self.center(tag, &label, bold(if active { AMBER } else { DIM }));
            if active && self.mono {
                self.buf
                    .set_style(tag, Style::new().add_modifier(Modifier::REVERSED));
            }
            self.hits.push((tag, Hit::Lane(lane)));
            let n = columns as usize;
            let mut first = t.chain.first[lane].min(path.len().saturating_sub(n));
            if active && !t.chain.drag.is_some_and(|d| d.moved) {
                let selected = t.row.saturating_sub(1);
                first = first.min(selected).max((selected + 1).saturating_sub(n));
            }
            t.chain.first[lane] = first;
            let cy = y + rows / 2;
            let start = x + left;
            for j in 0..columns {
                let dx = start + span * j / columns;
                let size = span * (j + 1) / columns - span * j / columns;
                let rect = Rect::new(dx, y, size, rows);
                let slot = Slot {
                    lane,
                    index: (first + j as usize).min(path.len()),
                };
                self.hits.push((rect, Hit::Pedal(slot)));
                let cell = Rect::new(dx + 1, y, size - 2, rows);
                let selected = active && t.row == slot.index + 1;
                self.text(dx, cy, 1, "─", RAIL);
                self.text(dx + size - 1, cy, 1, "─", RAIL);
                if let Some(fx) = path.get(slot.index) {
                    let lifted = t
                        .chain
                        .drag
                        .is_some_and(|d| d.moved && d.source == Source::Existing(slot));
                    self.pedal(cell, slot, fx, selected, lifted);
                } else if let Some(kind) = t
                    .chain
                    .drag
                    .filter(|d| d.gap == Some(slot) && slot.index == first + j as usize)
                    .and_then(|d| d.kind(board))
                {
                    let color = group(kind).1;
                    self.paint(cell, tint(color));
                    if rows > 1 {
                        let head = Rect::new(cell.x, y, cell.width, 1);
                        self.paint(head, color);
                        self.center(head, self.lang.insert(), bold(BG));
                    }
                    self.center(cell, name(kind, cell.width), bold(color));
                    if rows == 3 {
                        self.center(
                            Rect::new(cell.x, y + 2, cell.width, 1),
                            self.lang.release(),
                            DIM,
                        );
                    }
                } else {
                    self.paint(cell, BAR);
                    self.center(cell, "+", bold(if active { DIM } else { RAIL }));
                }
                if let Some(gap) = t.chain.drag.and_then(|d| d.gap) {
                    if gap.lane == lane && gap.index == first + j as usize {
                        self.mark_gap(dx, y, rows);
                    }
                    if gap.lane == lane && gap.index == first + n && j == columns - 1 {
                        self.mark_gap(dx + size - 1, y, rows);
                    }
                }
            }
            let l = start - 1;
            let r = start + span;
            for (col, can_scroll, label, offset) in [
                (l, first > 0, "◀", first.saturating_sub(1)),
                (r, first + n < path.len(), "▶", first + 1),
            ] {
                if can_scroll {
                    let arrow = Rect::new(col, y, 1, rows);
                    self.paint(arrow, KEY);
                    self.center(arrow, label, bold(INK));
                    self.hits.push((arrow, Hit::Edge(lane, offset)));
                } else {
                    self.text(col, cy, 1, "─", RAIL);
                }
            }
            if wide {
                self.text(r + 1, cy, 1, "─", RAIL);
            }
        }
    }

    fn mark_gap(&mut self, x: u16, y: u16, rows: u16) {
        for row in y..y + rows {
            self.text(x, row, 1, if row == y { "▼" } else { "┃" }, bold(AMBER));
        }
    }

    fn pedal(&mut self, cell: Rect, slot: Slot, fx: &Pedal, selected: bool, lifted: bool) {
        let (code, accent) = group(fx.kind);
        let enabled = fx.enabled && !lifted;
        let color = if enabled { accent } else { DIM };
        self.paint(
            cell,
            if selected {
                KEY
            } else if enabled {
                tint(color)
            } else {
                TILE
            },
        );
        if cell.height > 1 {
            let line = Rect::new(cell.x, cell.y, cell.width, 1);
            self.paint(line, if enabled { color } else { RAIL });
            let led = if fx.enabled { "●" } else { "○" };
            let tag = if cell.width >= 9 {
                format!("{led} {code} {:02}", slot.index + 1)
            } else {
                format!("{led} {:02}", slot.index + 1)
            };
            self.center(line, &tag, bold(if enabled { BG } else { INK }));
        }
        if cell.height == 1 && !fx.enabled {
            self.text(cell.right(), cell.y, 1, "○", DIM);
        }
        let label = name(fx.kind, cell.width);
        self.center(
            cell,
            label,
            bold(if selected {
                AMBER
            } else if enabled {
                INK
            } else {
                DIM
            }),
        );
        if cell.height == 3 {
            let detail = if lifted {
                self.lang.moving().to_string()
            } else if !fx.enabled {
                "BYPASS".into()
            } else if let Some(path) = fx.display_file() {
                super::label(Some(path))
            } else {
                let param = fx.kind.parameters()[0];
                let value = format!("{}{}", fx.values[0], param.unit);
                if width(param.name) + 1 + width(&value) <= cell.width {
                    format!("{} {value}", param.name)
                } else {
                    value
                }
            };
            self.center(Rect::new(cell.x, cell.y + 2, cell.width, 1), &detail, color);
        }
        if selected {
            if self.mono {
                self.buf
                    .set_style(cell, Style::new().add_modifier(Modifier::REVERSED));
            } else {
                self.text(cell.x - 1, cell.y + cell.height / 2, 1, "▸", bold(AMBER));
                if enabled || cell.height > 1 {
                    self.text(cell.right(), cell.y + cell.height / 2, 1, "◂", bold(AMBER));
                }
            }
        }
    }

    fn bank(&mut self, t: &Tools, area: Rect, pitch: u16) {
        let header = u16::from(area.height > 6 * pitch);
        for (i, (code, group, color, kinds)) in BANK.iter().enumerate() {
            let n = BANK.len() as u32;
            let x = area.x + (area.width as u32 * i as u32 / n) as u16;
            let w = area.x + (area.width as u32 * (i as u32 + 1) / n) as u16 - x - 1;
            let head = Rect::new(x, area.y, w, 1);
            if header != 0 {
                self.paint(head, tint(*color));
                let label = group(self.lang);
                let heading = if width(label) <= w { label } else { code };
                self.center(head, heading, bold(*color));
            }
            for (j, kind) in kinds.iter().enumerate() {
                let y = area.y + header + pitch * j as u16;
                let rect = Rect::new(x, y, w, pitch);
                let grabbed = t.chain.drag.is_some_and(|d| d.source == Source::New(*kind));
                self.hits.push((rect, Hit::Bank(*kind)));
                self.paint(
                    rect,
                    if grabbed {
                        *color
                    } else if j % 2 == 0 {
                        BAR
                    } else {
                        BG
                    },
                );
                let fg = if grabbed { BG } else { INK };
                if w >= 10 {
                    self.text(
                        x + 1,
                        y + pitch / 2,
                        1,
                        "+",
                        if grabbed { BG } else { *color },
                    );
                    self.text(x + 3, y + pitch / 2, w - 3, name(*kind, w - 3), fg);
                } else {
                    self.center(rect, name(*kind, w), fg);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bank_names_fit_four_column_slots_in_compact_view() {
        for kind in Kind::ALL {
            assert!(width(name(*kind, 4)) <= 4, "{}", kind.name());
        }
    }
}
