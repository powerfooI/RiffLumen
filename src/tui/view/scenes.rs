use super::*;

impl Screen<'_> {
    pub(super) fn scenes(&mut self, p: &Panel, area: Rect) {
        let Rect {
            x,
            y,
            width: w,
            height: h,
        } = area;
        let board = p.session.board();
        let selected = p.tools.scene;
        let wide = w >= 74 && h >= 11;
        let card_w = if wide { (w - 4) / 3 } else { w };
        let card_h = if wide { (h - 4).min(15) } else { 1 };
        for (i, (title, tint)) in [("CLEAN", JADE), ("RHYTHM", AMBER), ("LEAD", LILAC)]
            .into_iter()
            .enumerate()
        {
            let left = if wide { x + i as u16 * (card_w + 2) } else { x };
            let top = if wide { y } else { y + i as u16 };
            let card = Rect::new(left, top, card_w, card_h);
            let focused = i == selected;
            let active = board.scene_matches(i);
            self.paint(card, if focused { TILE } else { BAR });
            self.hits.push((card, Hit::Key(KeyCode::F(10 + i as u8))));
            let badge = Rect::new(left, top, 4, 1);
            self.paint(badge, if focused { tint } else { KEY });
            self.center(
                badge,
                &format!("S{}", i + 1),
                bold(if focused { BG } else { tint }),
            );
            self.text(
                left + 5,
                top,
                9,
                title,
                bold(if focused { INK } else { tint }),
            );
            let status = if board.scenes[i].is_none() {
                self.lang.scene_empty()
            } else if active {
                self.lang.scene_live()
            } else {
                self.lang.scene_ready()
            };
            if !wide {
                if let Some(cc) = board.scene_cc[i] {
                    self.text(left + w - 6, top, 6, &format!("CC {cc}"), tint);
                }
                self.text(
                    left + 15,
                    top,
                    w - if board.scene_cc[i].is_some() { 22 } else { 15 },
                    status,
                    if active { JADE } else { DIM },
                );
                continue;
            }
            self.text(left + card_w - 6, top, 5, &format!("F{}", 10 + i), DIM);
            self.text(
                left + 2,
                top + 2,
                card_w - 3,
                status,
                bold(if active { tint } else { DIM }),
            );
            if let Some(cc) = board.scene_cc[i] {
                self.text(left + card_w - 8, top + 2, 7, &format!("CC {cc}"), tint);
            }
            if let Some(s) = board.scenes[i] {
                let level = format!("IN {:+}   OUT {:+} dB", s.input_db, s.level_db);
                self.text(left + 2, top + 3, card_w - 3, &level, INK);
                for (n, fx) in board.pedals().take((card_h - 6) as usize).enumerate() {
                    let enabled = fx.scenes[i]
                        .as_ref()
                        .map_or(fx.enabled, |snapshot| snapshot.enabled);
                    let line = top + 5 + n as u16;
                    self.text(
                        left + 2,
                        line,
                        2,
                        if enabled { "●" } else { "○" },
                        if enabled { tint } else { RAIL },
                    );
                    self.text(
                        left + 5,
                        line,
                        card_w - 6,
                        fx.kind.name(),
                        if enabled { INK } else { DIM },
                    );
                }
            }
        }
        let top = if wide { y + card_h + 1 } else { y + 4 };
        let empty = board.scenes.iter().all(Option::is_none);
        let (action, key) = if empty {
            (self.lang.scene_seed(), 'd')
        } else {
            (self.lang.scene_store(), 'w')
        };
        let trails = if p.session.alternate().is_some() {
            self.lang.scene_isolated()
        } else if p.session.trails() {
            self.lang.scene_on()
        } else {
            self.lang.scene_off()
        };
        let half = (w - 1) / 2;
        self.button(Rect::new(x, top, half, 1), action, KEY, INK, key);
        self.button(
            Rect::new(x + half + 1, top, half, 1),
            trails,
            KEY,
            if p.session.trails() { JADE } else { DIM },
            'p',
        );
        if h >= 9 {
            let area = Rect::new(x, top + 2, half, 1);
            self.paint(area, BAR);
            self.center(area, self.lang.scene_clear(), DIM);
            self.hits.push((area, Hit::Key(KeyCode::Delete)));
            self.button(
                Rect::new(x + half + 1, top + 2, half, 1),
                self.lang.save_button(),
                BAR,
                INK,
                's',
            );
        }
    }
}
