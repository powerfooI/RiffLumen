//! Measurements are read only while this page is open. Compact terminals
//! keep both callback percentiles and all three failure counters visible.
use super::*;
use rifflumen::audio::{CallbackTime, Performance};

struct Row<'a>(&'a str, String, Option<f32>, Color);

fn number(n: Option<f32>) -> String {
    n.map_or_else(|| "—".into(), |v| format!("{v:.1}"))
}

impl Screen<'_> {
    pub(super) fn performance(&mut self, p: &Panel, area: Rect) {
        let stats = p
            .session
            .monitor
            .as_ref()
            .map(|m| m.controls().performance());
        self.metrics(p, area, stats);
    }

    fn metrics(&mut self, p: &Panel, area: Rect, stats: Option<Performance>) {
        let lang = self.lang;
        let format = p.session.format;
        let budget = format.size as f32 * 1e6 / format.rate as f32;
        let input = stats.and_then(|s| s.input_callback);
        let output = stats.and_then(|s| s.output_callback);
        let dsp = stats.map(|s| s.micros);
        let worst = stats.map(|s| s.max_micros);
        let frames = stats.filter(|s| s.capacity > 0);
        let queue = frames.map_or_else(
            || "—".into(),
            |s| format!("{} / {} fr", s.queued, s.capacity),
        );
        let peak = |i: usize| {
            let v = p.deck.meters[i].level;
            (v > 0.00001).then(|| 20. * v.log10())
        };
        let reduction = stats.map(|_| p.deck.reduction_db);
        let count =
            |f: fn(Performance) -> u32| stats.map_or_else(|| "—".into(), |s| f(s).to_string());
        let total = count(|s| s.xruns);
        let full = count(|s| s.overflows);
        let empty = count(|s| s.underflows);
        let device = count(|s| s.device_xruns);
        let warn = if p.deck.limiting { RED } else { AMBER };
        let faults = if stats.is_some_and(|s| s.xruns > 0) {
            RED
        } else {
            BLUE
        };

        if area.width < 78 || area.height < 12 {
            let callback = |v: Option<CallbackTime>| {
                format!(
                    "{}  P99 {} µs",
                    number(v.map(|s| s.latest_us)),
                    number(v.map(|s| s.p99_us))
                )
            };
            let rows = [
                (
                    format!("DSP {} / {budget:.0} µs", number(dsp)),
                    format!("MAX {}", number(worst)),
                    JADE,
                ),
                (lang.input_time().into(), callback(input), BLUE),
                (lang.output_time().into(), callback(output), BLUE),
                (
                    format!("{} {queue}", lang.fill()),
                    format!("XRUN {total}"),
                    faults,
                ),
                (
                    lang.xrun_short().into(),
                    format!("{full}/{empty}/{device}"),
                    faults,
                ),
                (
                    format!("IN {}", number(peak(0))),
                    format!("OUT {} dBFS", number(peak(1))),
                    JADE,
                ),
                (
                    format!("POST {}", number(peak(2))),
                    format!("{} {} dB", lang.red_label(), number(reduction)),
                    warn,
                ),
            ];
            for (i, (label, value, color)) in rows.iter().enumerate() {
                let y = area.y + i as u16;
                let w = width(value).min(area.width - 2);
                self.paint(
                    Rect::new(area.x, y, area.width, 1),
                    if i % 2 == 0 { TILE } else { BAR },
                );
                self.text(
                    area.x + 1,
                    y,
                    area.width.saturating_sub(w + 3),
                    label,
                    bold(*color),
                );
                self.text(area.right() - w - 1, y, w, value, INK);
            }
            return;
        }

        let time = |v: Option<f32>| v.map_or_else(|| "—".into(), |n| format!("{n:.1} µs"));
        let duration = |n: Option<f32>| n.map(|x| x / budget);
        let level = |i| peak(i).map_or_else(|| "—".into(), |n| format!("{n:.1} dBFS"));
        let bar = |i| peak(i).map(|n| (n + 60.) / 60.);
        let groups = [
            (
                "DSP",
                JADE,
                [
                    Row(lang.budget(), time(Some(budget)), None, INK),
                    Row(
                        lang.dsp_time(),
                        dsp.map_or_else(
                            || "—".into(),
                            |n| format!("{n:.1} µs  {:.1}%", n / budget * 100.),
                        ),
                        duration(dsp),
                        JADE,
                    ),
                    Row(lang.dsp_max(), time(worst), duration(worst), AMBER),
                    Row(
                        lang.fill(),
                        queue,
                        frames.map(|s| s.queued as f32 / s.capacity as f32),
                        BLUE,
                    ),
                ],
            ),
            (
                lang.levels_label(),
                AMBER,
                [
                    Row("IN", level(0), bar(0), JADE),
                    Row("OUT", level(1), bar(1), JADE),
                    Row("POST", level(2), bar(2), BLUE),
                    Row(
                        lang.red_label(),
                        reduction.map_or_else(|| "—".into(), |n| format!("{n:.1} dB")),
                        reduction.map(|n| n / 12.),
                        warn,
                    ),
                ],
            ),
            (
                lang.callback_label(),
                BLUE,
                [
                    Row(
                        lang.input_time(),
                        time(input.map(|s| s.latest_us)),
                        duration(input.map(|s| s.latest_us)),
                        BLUE,
                    ),
                    Row(
                        "IN   P99",
                        time(input.map(|s| s.p99_us)),
                        duration(input.map(|s| s.p99_us)),
                        LILAC,
                    ),
                    Row(
                        lang.output_time(),
                        time(output.map(|s| s.latest_us)),
                        duration(output.map(|s| s.latest_us)),
                        BLUE,
                    ),
                    Row(
                        "OUT  P99",
                        time(output.map(|s| s.p99_us)),
                        duration(output.map(|s| s.p99_us)),
                        LILAC,
                    ),
                ],
            ),
            (
                "XRUN",
                faults,
                [
                    Row(lang.xrun_total(), total, None, faults),
                    Row(lang.overflow(), full, None, INK),
                    Row(lang.underflow(), empty, None, INK),
                    Row(lang.device_xrun(), device, None, INK),
                ],
            ),
        ];
        let w = (area.width - 2) / 2;
        let stride = ((area.height - 1) / 2).min(12);
        let step = ((stride - 1) / 4).clamp(1, 2);
        for (i, (title, accent, rows)) in groups.iter().enumerate() {
            let x = area.x + i as u16 % 2 * (w + 2);
            let top = area.y + i as u16 / 2 * stride;
            self.paint(Rect::new(x, top, w, 1), KEY);
            self.text(x + 1, top, w - 2, title, bold(*accent));
            for (n, Row(tag, value, fill, color)) in rows.iter().enumerate() {
                let y = top + 1 + n as u16 * step;
                let fg = if *fill >= Some(1.) && *tag != lang.fill() {
                    RED
                } else {
                    *color
                };
                self.paint(
                    Rect::new(x, y, w, step),
                    if n % 2 == 0 { TILE } else { BAR },
                );
                self.text(x + 1, y, 14, tag, bold(fg));
                self.text(x + w - width(value) - 1, y, width(value), value, INK);
                if let Some(v) = fill {
                    let track = w.saturating_sub(18 + width(value));
                    if track >= 4 {
                        self.gauge(Rect::new(x + 15, y, track, 1), *v, fg);
                    }
                }
            }
        }
        if width(lang.dsp_note()) <= area.width {
            self.text(area.x, area.bottom() - 1, area.width, lang.dsp_note(), DIM);
        }
    }
}
