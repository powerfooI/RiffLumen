use super::*;

impl Screen<'_> {
    fn gauge(&mut self, line: Rect, fraction: f32, accent: Color) {
        self.paint(line, KEY);
        let used = (fraction.clamp(0., 1.) * line.width as f32).round() as u16;
        if used > 0 {
            self.paint(Rect::new(line.x, line.y, used, 1), accent);
            if self.mono {
                self.text(line.x, line.y, used, &"━".repeat(used as usize), INK);
            }
        }
    }

    pub(super) fn compare(&mut self, p: &Panel, area: Rect) {
        let Rect {
            x,
            y,
            width: w,
            height: h,
        } = area;
        let session = &p.session;
        let cmp = &p.tools.compare;
        let mut boards = [
            session.board(),
            session.alternate().unwrap_or(session.board()),
        ];
        if session.side_b() {
            boards.swap(0, 1);
        }
        let wide = w >= 76 && h >= 12;
        let card_h = if wide { (h - 5).min(11) } else { 2 };
        let card_w = if wide { (w - 2) / 2 } else { w };
        for (i, board) in boards.iter().enumerate() {
            let (letter, accent, key) = if i == 0 {
                ("A", AMBER, KeyCode::Left)
            } else {
                ("B", BLUE, KeyCode::Right)
            };
            let active = session.side_b() == (i == 1);
            let left = if wide { x + (card_w + 2) * i as u16 } else { x };
            let top = if wide { y } else { y + 2 * i as u16 };
            let rect = Rect::new(left, top, card_w, card_h);
            self.paint(rect, if active { TILE } else { BAR });
            self.hits.push((rect, Hit::Key(key)));
            let loud = cmp.level(board);
            let value = loud.map_or_else(
                || if cmp.pending() { "…" } else { "—" }.into(),
                |v| format!("{v:.1} LUFS"),
            );
            let gain = cmp.correction(board, Some(boards[1 - i]));
            let gain = gain.map_or_else(|| "—".into(), |v| format!("{v:+.1} dB"));
            let head = top + u16::from(wide);
            let badge = Rect::new(left + u16::from(wide), head, 3, 1);
            self.paint(badge, if active { accent } else { KEY });
            self.center(badge, letter, bold(if active { BG } else { accent }));
            self.text(
                left + 5,
                head,
                card_w - 6,
                &board.name,
                bold(if active { INK } else { DIM }),
            );
            if wide {
                let inside = card_w - 4;
                let mid = top + card_h - 4;
                for (index, lane) in board
                    .lanes
                    .iter()
                    .enumerate()
                    .take((card_h.saturating_sub(7)) as usize)
                {
                    let line = top + 3 + index as u16;
                    let tag = rifflumen::preset::LANES[index];
                    self.text(
                        left + 2,
                        line,
                        5,
                        tag,
                        bold(if lane.is_empty() { RAIL } else { accent }),
                    );
                    let names = lane
                        .iter()
                        .filter(|fx| fx.enabled)
                        .map(|fx| fx.kind.name())
                        .collect::<Vec<_>>()
                        .join(" › ");
                    self.text(
                        left + 8,
                        line,
                        inside - 6,
                        if names.is_empty() { "—" } else { &names },
                        DIM,
                    );
                }
                self.text(left + 2, mid, inside - 12, self.lang.estimate(), DIM);
                self.text(
                    left + card_w - 2 - width(&value),
                    mid,
                    12,
                    &value,
                    bold(accent),
                );
                self.gauge(
                    Rect::new(left + 2, mid + 1, inside, 1),
                    loud.map_or(0., |v| (v + 48.) / 48.),
                    accent,
                );
                self.text(left + 2, mid + 2, inside - 12, self.lang.trim(), DIM);
                self.text(
                    left + card_w - 2 - width(&gain),
                    mid + 2,
                    12,
                    &gain,
                    bold(INK),
                );
            } else {
                self.text(
                    left + 5,
                    head + 1,
                    card_w - 5,
                    &format!("{value}    {gain}"),
                    accent,
                );
            }
        }
        let top = if wide { y + card_h + 1 } else { y + 4 };
        let source = if p.tools.track.as_ref().is_some_and(|v| v.1) {
            self.lang.dry_reference()
        } else {
            self.lang.synth_reference()
        };
        let gap = match (cmp.level(boards[0]), cmp.level(boards[1])) {
            (Some(a), Some(b)) if w < 46 => format!("Δ  {:.1} LU", (a - b).abs()),
            (Some(a), Some(b)) => self.lang.level_gap((a - b).abs()),
            _ if cmp.pending() => self.lang.measuring().into(),
            _ => self.lang.weak_signal().into(),
        };
        let match_text = if cmp.enabled {
            self.lang.match_on()
        } else {
            self.lang.match_off()
        };
        self.button(
            Rect::new(x, top, 14, 1),
            match_text,
            if cmp.enabled { JADE } else { KEY },
            if cmp.enabled { BG } else { INK },
            'n',
        );
        self.text(x + 16, top, w - 16, &gap, bold(JADE));
        if w >= 74 {
            self.text(x + w - width(source), top, width(source), source, DIM);
        }
        let line = top + if h >= 16 { 3 } else { 1 };
        let buttons = [
            (self.lang.swap_label(), KeyCode::Tab),
            (
                if w < 48 {
                    self.lang.load_short()
                } else {
                    self.lang.load_label()
                },
                KeyCode::Char('l'),
            ),
            (
                if w < 48 {
                    self.lang.keep_short()
                } else {
                    self.lang.keep_label()
                },
                KeyCode::Char('c'),
            ),
        ];
        for (i, (label, code)) in buttons.iter().enumerate() {
            let slot = Rect::new(x + w / 3 * i as u16, line, w / 3 - 1, 1);
            self.paint(slot, TILE);
            self.center(slot, label, bold(INK));
            self.hits.push((slot, Hit::Key(*code)));
        }
        if line + 2 < area.bottom() {
            self.text(
                x,
                line + 2,
                w,
                if wide {
                    self.lang.matching_detail()
                } else {
                    source
                },
                DIM,
            );
        }
        if line + 4 < area.bottom() {
            let base = line + 4;
            let track = p.tools.track.as_ref().map_or_else(
                || self.lang.reamp_tip().to_owned(),
                |(path, _)| label(Some(path)),
            );
            let playing = p
                .session
                .monitor
                .as_ref()
                .is_some_and(|m| m.practice.playing());
            let mut x = x;
            for (key, title, on) in [
                (KeyCode::Char('y'), self.lang.reamp_button(), false),
                (
                    KeyCode::Char('o'),
                    self.lang.loop_button(),
                    p.tools.mix.repeat,
                ),
                (
                    KeyCode::Enter,
                    if playing {
                        self.lang.pause_button()
                    } else {
                        self.lang.play_button()
                    },
                    playing,
                ),
            ] {
                let a = Rect::new(x, base, 12, 1);
                self.paint(a, if on { JADE } else { KEY });
                self.center(a, title, bold(if on { BG } else { INK }));
                self.hits.push((a, Hit::Key(key)));
                x += 13;
            }
            self.text(x + 1, base, w.saturating_sub(40), &track, DIM);
        }
    }

    pub(super) fn performance(&mut self, p: &Panel, area: Rect) {
        let Rect {
            x,
            y,
            width: w,
            height: h,
        } = area;
        let format = p.session.format;
        let budget = format.size as f32 * 1e6 / format.rate as f32;
        let stats = p
            .session
            .monitor
            .as_ref()
            .map(|m| m.controls().performance());
        let timing = |n: f32| format!("{n:.1} µs   {:.1}%", 100. * n / budget);
        let empty = || "—".to_owned();
        let peak = |i: usize| {
            let level = p.deck.meters[i].level;
            if level > 0.00001 {
                format!("{:.1} dBFS", 20. * level.log10())
            } else {
                empty()
            }
        };
        let frames = stats.filter(|s| s.capacity > 0);
        let rows = [
            (self.lang.budget(), format!("{budget:.1} µs"), 0., INK),
            (
                self.lang.dsp_time(),
                stats.map_or_else(empty, |s| timing(s.micros)),
                stats.map_or(0., |s| s.micros / budget),
                JADE,
            ),
            (
                self.lang.dsp_max(),
                stats.map_or_else(empty, |s| timing(s.max_micros)),
                stats.map_or(0., |s| s.max_micros / budget),
                AMBER,
            ),
            (
                self.lang.fill(),
                frames.map_or_else(empty, |s| format!("{} / {} fr", s.queued, s.capacity)),
                frames.map_or(0., |s| s.queued as f32 / s.capacity as f32),
                BLUE,
            ),
            (
                "XRUN",
                stats.map_or_else(empty, |s| s.xruns.to_string()),
                0.,
                if stats.is_some_and(|s| s.xruns > 0) {
                    RED
                } else {
                    DIM
                },
            ),
            (
                "IN",
                peak(0),
                (20. * p.deck.meters[0].level.log10() + 60.) / 60.,
                JADE,
            ),
            (
                "OUT",
                peak(1),
                (20. * p.deck.meters[1].level.log10() + 60.) / 60.,
                JADE,
            ),
        ];
        let step = (h / 7).clamp(1, 3);
        for (i, (tag, value, fill, tint)) in rows.iter().enumerate() {
            let line = y + i as u16 * step;
            let tint = if *fill >= 1. && i != 3 { RED } else { *tint };
            self.paint(
                Rect::new(x, line, w, 1),
                if i % 2 == 0 { TILE } else { BAR },
            );
            self.text(x + 1, line, 14, tag, bold(tint));
            self.text(
                x + w - width(value) - 1,
                line,
                width(value),
                value,
                bold(INK),
            );
            if w > 58 && !matches!(i, 0 | 4) {
                self.gauge(Rect::new(x + 16, line, w - 40, 1), *fill, tint);
            }
        }
        if h > 7 * step {
            self.text(x, y + 7 * step, w, self.lang.dsp_note(), DIM);
        }
    }
}
