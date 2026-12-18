//! Selected pedal parameters, with a compact strip for small terminals.
use super::*;

impl Screen<'_> {
    pub(super) fn inspector(&mut self, board: &Preset, t: &Tools, area: Rect) {
        let fx = t
            .row
            .checked_sub(1)
            .and_then(|i| board.lanes[t.lane].get(i));
        let title = fx.map_or("MASTER", |p| p.kind.name());
        let lang = self.lang;
        let params = |i: usize| -> (&str, &str, i16, i16, i16) {
            if let Some(fx) = fx {
                let spec = fx.kind.parameters()[i];
                (spec.name, spec.unit, fx.values[i], spec.min, spec.max)
            } else {
                [
                    ("Input", "dB", board.input_db, -24, 24),
                    ("Level", "dB", board.level_db, -48, 24),
                    (
                        if board.lanes[1].is_empty() && area.width >= 100 && area.height >= 7 {
                            lang.mix_idle()
                        } else {
                            "B mix"
                        },
                        "%",
                        board.blend as i16,
                        0,
                        100,
                    ),
                ][i]
            }
        };
        let num = fx.map_or(3, |f| f.kind.parameters().len());
        let readout = |i, value, unit: &str, gap: &str| {
            if let Some(label) = fx.and_then(|p| p.kind.choices(i).get(value as usize)) {
                label.to_string()
            } else if fx.is_some_and(|p| matches!(p.kind, V30 | Speaker))
                && matches!((i, value), (1, 19) | (2, 20001))
            {
                "OFF".to_string()
            } else {
                format!("{value}{gap}{unit}")
            }
        };
        let x = area.x;
        let k = t.param;
        let wide = area.width >= 75;
        let inset = u16::from(area.height >= 4);
        let height = (area.height - 2 * inset).min(11);
        let y = area.y + (area.height - height) / 2;
        if !wide || height == 1 {
            let (name, unit, value, _, _) = params(k);
            let left = (area.width / 3).min(20);
            self.text(x, y, left, title, bold(AMBER));
            self.text(
                x + left + 1,
                y,
                area.width - left - 1,
                &format!("{}/{}  {name} {}", k + 1, num, readout(k, value, unit, "")),
                JADE,
            );
            if height > 1 {
                let n = area.width / num as u16;
                for i in 0..num {
                    let (name, _, _, _, _) = params(i);
                    let r = Rect::new(x + i as u16 * n, y + 1, n - 1, height - 1);
                    self.hits.push((r, Hit::Parameter(i)));
                    self.paint(r, if k == i { KEY } else { BAR });
                    self.center(r, name, if k == i { JADE } else { INK });
                }
            } else {
                self.hits.push((area, Hit::Parameter(k)));
            }
            return;
        }

        let side = (area.width / 4).min(28);
        let panel = Rect::new(x, y, side - 1, height);
        self.paint(panel, TILE);
        // Tab cycles all controls. Clicking a multi-page title advances by three.
        let first = (k / 3) * 3;
        let visible = (num - first).min(3);
        let caption = match fx {
            Some(fx) if num > 3 => {
                let next = (first + visible) % num;
                self.hits
                    .push((Rect::new(x, y, side - 1, 1), Hit::Parameter(next)));
                format!(
                    "{}  {}/{} ›",
                    name(fx.kind, side.saturating_sub(10)),
                    first / 3 + 1,
                    num.div_ceil(3)
                )
            }
            Some(_) => format!("{}{:02}  {title}", LANES[t.lane], t.row),
            None => format!("{}  /  MASTER", LANES[t.lane]),
        };
        self.text(x + 1, y, side - 3, &caption, bold(AMBER));
        if let Some(fx) = fx {
            let on = Rect::new(x + 1, y + height - 1, 8, 1);
            self.paint(on, if fx.enabled { tint(JADE) } else { KEY });
            self.center(
                on,
                if fx.enabled { "● ON" } else { "○ OFF" },
                bold(if fx.enabled { JADE } else { DIM }),
            );
            self.hits.push((on, Hit::Key(KeyCode::Enter)));
            self.button(
                Rect::new(x + side - 9, y + height - 1, 8, 1),
                self.lang.remove(),
                BAR,
                ROSE,
                'd',
            );
            if height >= 3 {
                let cc = |v: Option<u8>| v.map_or("—".into(), |n| n.to_string());
                let status = if let Some([heel, toe]) = fx.expression[k] {
                    format!("CC {} {heel}→{toe}", cc(fx.cc(k)))
                } else if fx.cc(k).is_some() || fx.midi[3].is_some() {
                    format!("CC {}  /  ON {}", cc(fx.cc(k)), cc(fx.midi[3]))
                } else if let Some(f) = &fx.file {
                    label(Some(f))
                } else {
                    format!("{}  ·  {} / {num}", group(fx.kind).0, k + 1)
                };
                self.text(x + 1, y + (height - 1) / 2, side - 3, &status, DIM);
            }
        } else {
            self.text(
                x + 1,
                y + height - 1,
                side - 3,
                if board.lanes[1].is_empty() {
                    if side >= 23 {
                        self.lang.a_only()
                    } else {
                        "A ONLY"
                    }
                } else {
                    "A + B   →   POST"
                },
                DIM,
            );
        }
        let span = (area.width - side + 1) / visible as u16;
        for j in 0..visible {
            let i = first + j;
            let color = [AMBER, JADE, LILAC][j];
            let (name, unit, value, min, max) = params(i);
            let amount = (value - min) as f32 / (max - min) as f32;
            let dx = x + side + span * j as u16;
            let r = Rect::new(dx, y, span - 1, height);
            self.hits.push((r, Hit::Parameter(i)));
            self.paint(r, if k == i { KEY } else { TILE });
            let readout = readout(i, value, unit, " ");
            if height >= 5 {
                let cap = Rect::new(dx, y, r.width, 1);
                if k == i {
                    self.paint(cap, color);
                }
                self.center(cap, name, bold(if k == i { BG } else { color }));
                let size = (height - 2).min((span - 1) / 2);
                dial::draw(
                    self.buf,
                    Rect::new(dx + (span - 1) / 2 - size, y + 1, 2 * size, size),
                    amount,
                    color,
                );
                self.center(
                    Rect::new(dx, r.bottom() - 1, r.width, 1),
                    &readout,
                    bold(INK),
                );
            } else {
                let value_width = width(&readout);
                self.text(dx + 1, y, r.width - value_width - 2, name, bold(color));
                self.text(r.right() - value_width - 1, y, value_width, &readout, INK);
                let bar = (r.width - 2) as usize;
                self.text(dx + 1, r.bottom() - 1, r.width - 2, &"─".repeat(bar), RAIL);
                self.text(
                    dx + 1,
                    r.bottom() - 1,
                    r.width - 2,
                    &"━".repeat((bar as f32 * amount).round() as usize),
                    color,
                );
            }
            if k == i && self.mono {
                self.buf
                    .set_style(r, Style::new().add_modifier(Modifier::REVERSED));
            }
        }
    }
}
