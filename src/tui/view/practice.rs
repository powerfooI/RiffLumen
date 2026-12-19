//! Practice transport, beat markers and waveform display.
use super::{pages::window, *};
use rifflumen::session::Transport;

impl Screen<'_> {
    pub(super) fn practice(&mut self, p: &Panel, area: Rect) {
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
            format!("KEY        {:+} st", t.semitones),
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
                t.region_start,
                t.region_end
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

    fn beats(&mut self, t: &Transport, area: Rect, beat: u8) {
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

    fn waveform(&mut self, t: &Transport, area: Rect, pos: f32) {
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
        let (cursor, a, b) = (column(pos), column(t.region_start), column(t.region_end));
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
            } else if t.region_end > t.region_start && (a..=b).contains(&i) {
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
        if t.region_start > 0. || t.region_end > 0. {
            self.text(area.x + a as u16, area.y, 1, "A", bold(LILAC));
        }
        if t.region_end > t.region_start {
            self.text(area.x + b as u16, area.y, 1, "B", bold(LILAC));
        }
    }
}
