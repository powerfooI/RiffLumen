//! Live callback statistics are sampled only while this panel is visible.
use super::*;
use crate::rig::Calibration;
use rifflumen::{audio::Performance, editor::Global};
use std::time::{Duration, Instant};

#[derive(Default)]
pub(crate) struct Stats {
    sample: Option<Performance>,
    last: Option<Instant>,
    budget: f32,
    lang: Language,
}

impl Studio {
    pub(crate) fn refresh_stats(&mut self, cx: &mut Context<Self>) {
        if self.rig.page != Page::Diagnostics {
            return;
        }
        let session = &self.rig.session;
        self.diagnostics.update(cx, |stats, cx| {
            if stats.sample.is_some() == session.is_monitoring()
                && stats.lang == self.rig.language
                && stats
                    .last
                    .is_some_and(|t| t.elapsed() < Duration::from_millis(250))
            {
                return;
            }
            let format = session.format();
            stats.last = Some(Instant::now());
            stats.sample = session.performance();
            stats.budget = format.size as f32 * 1e6 / format.rate as f32;
            stats.lang = self.rig.language;
            cx.notify();
        });
    }

    fn gain_slider(&self, gain: Global, cx: &mut Context<Self>) -> ui::ValueControl {
        let r = &self.rig;
        let spec = gain.spec();
        let locked = r.session.locks().get(rifflumen::dsp::locks::Lock::Input);
        let current = if gain == Global::Input {
            locked.map(|v| v[0])
        } else {
            None
        }
        .unwrap_or_else(|| gain.value(r.session.board()));
        let (id, title, color) = if gain == Global::Input {
            (
                "trim",
                if locked.is_some() {
                    r.text("Input (locked)", "输入（已锁定）")
                } else {
                    r.text("Input trim", "输入增益")
                },
                MINT,
            )
        } else {
            ("level", r.text("Preset output", "预设输出"), BLUE)
        };
        ui::slider(id)
            .label(title)
            .range(spec.min..=spec.max)
            .default_value(spec.default)
            .value(current)
            .display(format!("{current:+} dB"))
            .accent(color)
            .on_gesture(
                cx.listener(move |s, &begin, _, cx| s.apply(Action::GainGesture(gain, begin), cx)),
            )
            .on_change(cx.listener(move |s, &v, _, cx| s.apply(Action::Gain(gain, v), cx)))
    }

    pub(super) fn diagnostics_page(&self, short: bool, cx: &mut Context<Self>) -> Div {
        let r = &self.rig;
        let live = r.session.is_monitoring();
        let enabled = live && !r.session.bypassed();
        let waiting = matches!(r.calibration, Calibration::Measuring);
        let hint = if !live {
            r.text("Press Space to start monitoring.", "按空格开启监听。")
        } else if !enabled {
            r.text("Turn off bypass to measure.", "请先关闭旁通。")
        } else if waiting {
            r.text(
                "Measuring… Keep playing for 3 seconds.",
                "正在测量，请持续弹奏 3 秒。",
            )
        } else if matches!(r.calibration, Calibration::Ready(_)) {
            if r.suggested_gain(Global::Level).is_none()
                && r.suggested_gain(Global::Input).is_none()
            {
                r.text(
                    "Check your input and measure again.",
                    "请检查输入信号后重新测量。",
                )
            } else {
                r.text(
                    "Apply one suggestion, then measure again.",
                    "应用一项建议后，请重新测量。",
                )
            }
        } else {
            r.text(
                "Start measuring and play at your usual strength.",
                "开始测量后，用平时的力度弹奏。",
            )
        };
        let apply = |gain, name: &str, id: &'static str, cx: &mut Context<Self>| {
            let v = r.suggested_gain(gain);
            action_button(
                id,
                format!(
                    "{}  {}",
                    name,
                    v.map_or_else(|| "—".into(), |n| format!("{n:+} dB"))
                ),
                MINT,
                Action::ApplyGain(gain),
                enabled && v.is_some(),
                cx,
            )
        };
        let pad = if short { 16. } else { 22. };
        let panel = || ui::panel().min_w_0().h_full().flex_1().p(px(pad));
        row()
            .flex_1()
            .min_h_0()
            .mx_5()
            .mb_4()
            .gap_4()
            .child(
                panel()
                    .justify_between()
                    .child(
                        row()
                            .justify_between()
                            .child(ui::heading(
                                Icon::Sliders,
                                r.text("Gain staging", "增益设置"),
                                MINT,
                            ))
                            .gap_2()
                            .child(self.tone_context(r.text("Preset", "预设"))),
                    )
                    .child(self.gain_slider(Global::Input, cx))
                    .child(self.gain_slider(Global::Level, cx))
                    .child(label(
                        r.text(
                            "Master changes only the monitor level.",
                            "总音量仅调节监听音量。",
                        ),
                        12.,
                        DIM,
                    ))
                    .child(div().h(px(1.)).bg(rgb(EDGE)))
                    .child(
                        row()
                            .justify_between()
                            .child(ui::heading(
                                Icon::Wave,
                                r.text("Calibration", "电平校准"),
                                GOLD,
                            ))
                            .child(action_button(
                                "measure",
                                ui::shortcut(r.text("Measure 3 s", "测量 3 秒"), "G"),
                                GOLD,
                                Action::Calibrate,
                                enabled && !waiting,
                                cx,
                            )),
                    )
                    .child(label(hint, 13., if waiting { GOLD } else { DIM }))
                    .child(
                        row()
                            .gap_2()
                            .child(apply(
                                Global::Input,
                                r.text("Set input", "应用输入"),
                                "apply-in",
                                cx,
                            ))
                            .child(apply(
                                Global::Level,
                                r.text("Set output", "应用输出"),
                                "apply-out",
                                cx,
                            )),
                    ),
            )
            .child(
                panel()
                    .gap_3()
                    .child(
                        row()
                            .justify_between()
                            .child(ui::heading(
                                Icon::Meter,
                                r.text("Audio performance", "音频性能"),
                                BLUE,
                            ))
                            .child(self.close_button("exit-stats", cx)),
                    )
                    .child(self.diagnostics.clone()),
            )
    }
}

impl Render for Stats {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let s = self.sample;
        let l = self.lang;
        let zh = l == Language::Chinese;
        let micros = |v: Option<f32>| v.map_or_else(|| "—".into(), |x| format!("{x:.1} µs"));
        let count = |f: fn(Performance) -> u32| s.map_or_else(|| "—".into(), |s| f(s).to_string());
        let line = |title: &str, value: String, color| {
            row()
                .justify_between()
                .child(label(title.to_string(), 13., DIM))
                .child(mono(value, 13., color))
        };
        let rule = ui::divider;
        let load = s.and_then(|s| budget_share(s.micros, self.budget));
        let peak = s.and_then(|s| budget_share(s.max_micros, self.budget));
        let color = match load {
            Some(v) if v >= 1. => RED,
            Some(v) if v >= 0.75 => GOLD,
            _ => MINT,
        };
        let gauge = col()
            .bg(rgb(WELL))
            .p_3()
            .rounded_md()
            .gap_2()
            .child(
                row()
                    .justify_between()
                    .child(label(
                        if zh {
                            "DSP 时间占比"
                        } else {
                            "DSP block usage"
                        },
                        13.,
                        SILVER,
                    ))
                    .child(mono(
                        load.map_or_else(|| "—".into(), |x| format!("{:.1} %", 100. * x)),
                        16.,
                        color,
                    )),
            )
            .child(
                div()
                    .h(px(6.))
                    .relative()
                    .rounded_sm()
                    .overflow_hidden()
                    .bg(rgb(EDGE))
                    .when_some(load, |v, x| {
                        v.child(div().h_full().w(gpui::relative(x.min(1.))).bg(rgb(color)))
                    })
                    .when_some(peak, |v, x| {
                        v.child(
                            div()
                                .absolute()
                                .top_0()
                                .h_full()
                                .left(gpui::relative(x.min(0.99)))
                                .w(px(2.))
                                .bg(rgb(if x >= 1. { RED } else { GOLD })),
                        )
                    }),
            )
            .child(line(l.budget(), micros(Some(self.budget)), DIM));
        let fault = if s.is_some_and(|s| s.xruns > 0) {
            RED
        } else {
            FG
        };
        col()
            .flex_1()
            .justify_between()
            .child(gauge)
            .child(line(
                if zh {
                    "DSP  最近一块"
                } else {
                    "DSP  Last block"
                },
                micros(s.map(|s| s.micros)),
                MINT,
            ))
            .child(line(
                if zh { "DSP  峰值" } else { "DSP  Maximum" },
                micros(s.map(|s| s.max_micros)),
                MINT,
            ))
            .child(rule())
            .child(line(
                "IN    P99",
                micros(s.and_then(|s| s.input_callback).map(|v| v.p99_us)),
                BLUE,
            ))
            .child(line(
                "OUT   P99",
                micros(s.and_then(|s| s.output_callback).map(|v| v.p99_us)),
                BLUE,
            ))
            .child(line(
                l.fill(),
                s.filter(|s| s.capacity > 0).map_or_else(
                    || "—".into(),
                    |s| format!("{} / {} fr", s.queued, s.capacity),
                ),
                FG,
            ))
            .child(rule())
            .child(line("XRUN", count(|s| s.xruns), fault))
            .child(
                row().justify_between().children(
                    [
                        (if zh { "上溢" } else { "Overrun" }, count(|s| s.overflows)),
                        (
                            if zh { "下溢" } else { "Underrun" },
                            count(|s| s.underflows),
                        ),
                        (
                            if zh { "设备" } else { "Device" },
                            count(|s| s.device_xruns),
                        ),
                    ]
                    .map(|(title, value)| {
                        row()
                            .gap_1p5()
                            .child(label(title, 12., DIM))
                            .child(mono(value, 13., fault))
                    }),
                ),
            )
            .child(label(
                if zh {
                    "OUT 限幅前  |  POST 限幅后  |  GR 增益衰减"
                } else {
                    "OUT pre-limiter  |  POST protected  |  GR reduction"
                },
                12.,
                DIM,
            ))
    }
}

// This is time per audio block relative to its deadline, independent of
// process CPU usage. A missed deadline must remain visible above 100%.
fn budget_share(micros: f32, budget: f32) -> Option<f32> {
    (micros.is_finite() && micros >= 0. && budget.is_finite() && budget > 0.)
        .then(|| micros / budget)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn block_usage_handles_overruns_and_missing_timing() {
        assert_eq!(budget_share(500., 2000.), Some(0.25));
        assert_eq!(budget_share(3000., 2000.), Some(1.5));
        assert_eq!(budget_share(0., 0.), None);
        assert_eq!(budget_share(f32::NAN, 100.), None);
    }
}
