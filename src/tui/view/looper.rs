use super::*;
use rifflumen::practice::looper::Mode;

impl Screen<'_> {
    pub(super) fn looper(&mut self, p: &Panel, area: Rect) {
        let Rect {
            x,
            y,
            width: w,
            height: h,
        } = area;
        let t = &p.session.transport;
        let m = p.session.monitor.as_ref();
        let state = m.map(|m| m.practice.looper.status()).unwrap_or_default();
        let (title, tint) = match state.mode {
            Mode::Empty => (
                if m.is_some() {
                    self.lang.loop_empty()
                } else {
                    self.lang.loop_offline()
                },
                DIM,
            ),
            Mode::Recording => (self.lang.loop_record(), RED),
            Mode::Armed => (self.lang.loop_armed(), AMBER),
            Mode::Closing => (self.lang.loop_closing(), AMBER),
            Mode::Playing => (self.lang.loop_play(), JADE),
            Mode::Overdub => (self.lang.loop_dub(), RED),
            Mode::Stopped => (self.lang.loop_stop(), LILAC),
        };
        let wide = w >= 74 && h >= 13;
        let pad = u16::from(wide) * 2;
        let top = y + pad;
        self.paint(Rect::new(x, y, w, if wide { 7 } else { 2 }), BAR);
        let bpm = format!("{} BPM", t.mix.bpm);
        self.text(x + pad, top, w - pad - 10, title, bold(tint));
        self.hits.push((
            Rect::new(x, top, w - 10, 1),
            Hit::Key(if m.is_some() {
                KeyCode::Enter
            } else {
                KeyCode::Char(' ')
            }),
        ));
        self.text(x + w - pad - 7, top, 7, &bpm, bold(AMBER));
        let length = state.frames as f32 / p.session.format.rate as f32;
        if wide {
            self.text(
                x + w / 2 - 7,
                top,
                16,
                &format!("{length:05.2} / 30.00 s"),
                bold(INK),
            );
        }
        let rail = Rect::new(x + pad, top + 1 + u16::from(wide), w - pad * 2, 1);
        let fraction = if matches!(state.mode, Mode::Recording | Mode::Closing) {
            length / 30.
        } else {
            state.progress as f32 * 0.001
        };
        self.paint(rail, KEY);
        self.paint(
            Rect::new(rail.x, rail.y, (fraction * rail.width as f32) as u16, 1),
            tint,
        );
        let beat = m.map_or(0, |m| m.practice.beat());
        for i in 0..t.mix.beats {
            let start = rail.x + rail.width * i as u16 / t.mix.beats as u16;
            self.text(
                start,
                rail.y,
                1,
                if beat == i + 1 { "●" } else { "│" },
                if beat == i + 1 { AMBER } else { RAIL },
            );
        }
        let o = t.loop_options;
        let drum = [self.lang.loop_drums(), "Rock", "Dance", "Funk"][t.drums as usize];
        let controls = [
            (
                'F',
                if o.wet {
                    self.lang.loop_wet()
                } else {
                    self.lang.loop_dry()
                },
                BLUE,
            ),
            (
                'I',
                if o.quantize {
                    self.lang.loop_bar()
                } else {
                    self.lang.loop_free()
                },
                JADE,
            ),
            (
                'Z',
                if o.reverse {
                    self.lang.loop_rev()
                } else {
                    self.lang.loop_fwd()
                },
                LILAC,
            ),
            ('O', if o.half { "½×" } else { "1×" }, INK),
            ('D', drum, AMBER),
        ];
        let row = y + if wide { 8 } else { 2 };
        for (i, (key, name, color)) in controls.into_iter().enumerate() {
            let i = i as u16;
            let (left, top, n) = if wide {
                (x + i * w / 5, row, w / 5 - 1)
            } else {
                (x + i % 3 * (w / 3), row + i / 3, w / 3)
            };
            let label = format!("{key} {name}");
            let tile = Rect::new(left, top, n, if wide { 3 } else { 1 });
            self.paint(tile, TILE);
            self.center(
                Rect::new(left, top + u16::from(wide), n, 1),
                &label,
                bold(color),
            );
            self.hits
                .push((tile, Hit::Key(KeyCode::Char(key.to_ascii_lowercase()))));
        }
        if !wide {
            self.text(
                x + (w / 3) * 2,
                row + 1,
                w / 3,
                &format!("{length:.2}s"),
                INK,
            );
        }
        if wide && h >= 16 {
            for (i, (key, label, code, color)) in [
                ("↵", self.lang.loop_main(), KeyCode::Enter, RED),
                ("P", self.lang.loop_pause(), KeyCode::Char('p'), AMBER),
                ("Y", self.lang.loop_undo(), KeyCode::Char('y'), BLUE),
            ]
            .into_iter()
            .enumerate()
            {
                let tile = Rect::new(x + i as u16 * w / 3, y + 12, w / 3 - 1, 3);
                self.paint(tile, BAR);
                self.center(
                    Rect::new(tile.x, tile.y + 1, tile.width, 1),
                    &format!("{key}  {label}"),
                    bold(color),
                );
                self.hits.push((tile, Hit::Key(code)));
            }
        }
        if wide && h >= 18 {
            self.text(x, y + 16, w, self.lang.loop_limit(), DIM);
        }
    }
}
