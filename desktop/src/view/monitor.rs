use super::*;
use rifflumen::session::MASTER_LIMIT_DB;
use rifflumen_ui::{level_meter, logo, tuner, Pitch, Tuning};

pub(super) fn channel_label(input: bool, index: usize, channels: usize) -> String {
    let n = if input { index + 1 } else { index * 2 + 1 };
    if input || n >= channels {
        format!("CH {n:02}")
    } else {
        format!("CH {n:02}–{:02}", n + 1)
    }
}

impl Studio {
    fn device(&self, input: bool, cx: &mut Context<Self>) -> Stateful<Div> {
        let session = &self.rig.session;
        let (devices, sel) = if input {
            (session.inputs(), session.input())
        } else {
            (session.outputs(), session.output())
        };
        let dev = devices.get(sel.index);
        let title = dev.map_or(self.rig.language.no_device(), |d| d.name.as_str());
        let channels = dev.map_or("—".to_owned(), |d| {
            channel_label(input, sel.channel, d.channels)
        });
        let kind = if input { "IN" } else { "OUT" };
        row()
            .id(kind)
            .cursor_pointer()
            .h(px(45.))
            .min_w_0()
            .flex_1()
            .gap_2()
            .px_3()
            .rounded_md()
            .hover(|s| s.bg(rgb(TILE)))
            .child(mono(kind, 12., if input { MINT } else { BLUE }))
            .child(label(title.to_string(), 13., FG).min_w_0().truncate())
            .child(mono(
                if sel.pending() {
                    "…".into()
                } else {
                    channels
                },
                11.,
                DIM,
            ))
            .child(Icon::Down.draw(DIM))
            .on_click(cx.listener(move |s, _, _, cx| {
                s.overlays.close_menus();
                s.routing = Some(input);
                cx.notify()
            }))
    }

    pub(super) fn header(&self, cx: &mut Context<Self>) -> Div {
        let r = &self.rig;
        let live = r.session.is_monitoring();
        let tune = r.page == Page::Tuner;
        let practice = r.page == Page::Practice;
        let reamp = r.session.transport().reamp() && r.playing();
        let name = if live {
            Icon::Stop.before(r.text("Stop", "停止监听"))
        } else {
            Icon::Play.before(r.text("Monitor", "开始监听"))
        };
        row()
            .size_full()
            .border_b_1()
            .border_color(rgb(EDGE))
            .bg(rgb(SURFACE))
            .pr_5()
            .child(
                row()
                    .gap_3()
                    .pl_5()
                    .w(px(214.))
                    .flex_shrink_0()
                    .child(logo())
                    .child(strong("RiffLumen", 21., FG)),
            )
            .child(self.device(true, cx))
            .child(div().w(px(1.)).h(px(20.)).bg(rgb(EDGE)))
            .child(self.device(false, cx))
            .child(
                row()
                    .gap_3()
                    .ml_4()
                    .when(r.recording(), |v| {
                        v.child(
                            button(
                                "rec-stop",
                                Icon::Stop.before("REC"),
                                RED,
                                Action::PracticeCommand(crate::rig::Jam::Record),
                                cx,
                            )
                            .bg(rgb(DANGER_BG)),
                        )
                    })
                    .child(
                        button(
                            "practice",
                            if reamp {
                                r.text("J   Reamp", "J   干声重放")
                            } else {
                                r.text("J   Practice", "J   练习")
                            },
                            if reamp {
                                MINT
                            } else if practice {
                                GOLD
                            } else {
                                FG
                            },
                            Action::Practice,
                            cx,
                        )
                        .h(px(36.))
                        .bg(rgb(if practice { WARM } else { TILE })),
                    )
                    .child(
                        button(
                            "tuner",
                            r.text("T   Tuner", "T   调音器"),
                            if tune { GOLD } else { FG },
                            Action::Tuner,
                            cx,
                        )
                        .h(px(36.))
                        .bg(rgb(if tune { WARM } else { TILE })),
                    )
                    .child(
                        button("start", name, BG, Action::Listen, cx)
                            .h(px(36.))
                            .w(px(115.))
                            .bg(rgb(if live { MINT } else { GOLD })),
                    ),
            )
    }

    pub(super) fn footer(&self, cx: &mut Context<Self>) -> Div {
        let r = &self.rig;
        let session = &r.session;
        let master = session.master_db();
        let live = session.is_monitoring();
        let color = if live { MINT } else { SOFT };
        let footer = col().w_full().flex_shrink_0();
        footer.child(
            row()
                .w_full()
                .h(px(76.))
                .bg(rgb(SURFACE))
                .border_t_1()
                .border_color(rgb(EDGE))
                .pr_4()
                .gap_3()
                .child(
                    col()
                        .id("settings")
                        .cursor_pointer()
                        .hover(|s| s.bg(rgb(TILE)))
                        .on_click(cx.listener(|s, _, _, cx| s.apply(Action::StudioSettings, cx)))
                        .w(px(214.))
                        .h_full()
                        .justify_center()
                        .border_r_1()
                        .border_color(rgb(LINE))
                        .pl_4()
                        .flex_shrink_0()
                        .gap_1()
                        .child(
                            row()
                                .gap_2()
                                .child(div().size(px(7.)).rounded_full().bg(rgb(color)))
                                .child(mono(if live { "LIVE" } else { "STOPPED" }, 11., color)),
                        )
                        .child(mono(
                            format!(
                                "{} kHz  /  {} frames",
                                session.format().rate as f32 / 1000.,
                                session.format().size
                            ),
                            11.,
                            DIM,
                        ))
                        .child({
                            let n = session.locks().count();
                            let bank = &r.shelf.instruments;
                            let title = if let Some(i) = bank.active(session) {
                                format!("F4   {}", bank.entries()[i].name)
                            } else if n > 0 {
                                format!("F4   {} · {n}", r.text("Locked", "已锁定"))
                            } else {
                                r.text("F4   Studio", "F4   设置").into()
                            };
                            row().gap_2().child(Icon::Sliders.draw(DIM)).child(
                                mono(
                                    title,
                                    11.,
                                    if n > 0
                                        || matches!(
                                            r.page,
                                            Page::Locks | Page::Audio | Page::Instruments
                                        )
                                    {
                                        GOLD
                                    } else {
                                        BLUE
                                    },
                                )
                                .truncate()
                                .min_w_0(),
                            )
                        }),
                )
                .child(
                    row()
                        .id("diagnostics")
                        .px_2()
                        .rounded_md()
                        .cursor_pointer()
                        .flex_1()
                        .min_w_0()
                        .gap_3()
                        .child(self.meters.clone())
                        .child({
                            let open = r.page == Page::Diagnostics;
                            let tint = if open { GOLD } else { DIM };
                            row()
                                .gap_1()
                                .child(ui::keycap("F9"))
                                .child(Icon::vertical(!open).draw(tint))
                        })
                        .hover(|s| s.bg(rgb(TILE)))
                        .on_click(cx.listener(|s, _, _, cx| s.apply(Action::Diagnostics, cx))),
                )
                .child(
                    ui::segments()
                        .child(
                            button(
                                "bypass",
                                Icon::Bypass.before(r.text("Bypass", "旁通")),
                                if session.bypassed() { GOLD } else { SILVER },
                                Action::Bypass,
                                cx,
                            )
                            .px_2()
                            .bg(rgb(if session.bypassed() { WARM } else { WELL }))
                            .when(r.page != Page::Practice, |v| {
                                v.tooltip(ui::tooltip(
                                    r.text("Bypass effects   B", "旁通效果链   B"),
                                ))
                            }),
                        )
                        .child(
                            button(
                                "mute",
                                Icon::Muted.before(r.text("Mute", "静音")),
                                if session.muted() { RED } else { SILVER },
                                Action::Mute,
                                cx,
                            )
                            .px_2()
                            .bg(rgb(if session.muted() { DANGER_BG } else { WELL }))
                            .tooltip(ui::tooltip(r.text("Mute output   M", "输出静音   M"))),
                        ),
                )
                .child(div().h(px(32.)).w(px(1.)).bg(rgb(EDGE)))
                .child(
                    row()
                        .gap_2()
                        .child(Icon::Speaker.draw(DIM))
                        .child(label(r.text("Master", "总音量"), 12., DIM))
                        .child(
                            ui::segments()
                                .child(
                                    action_button(
                                        "down",
                                        Icon::Minus,
                                        FG,
                                        Action::Master(-1),
                                        master > -MASTER_LIMIT_DB,
                                        cx,
                                    )
                                    .size(px(28.))
                                    .bg(rgb(RAIL)),
                                )
                                .child(
                                    mono(
                                        format!("{master:+} dB"),
                                        13.,
                                        if master > 0 { GOLD } else { FG },
                                    )
                                    .w(px(62.))
                                    .text_center(),
                                )
                                .child(
                                    action_button(
                                        "up",
                                        Icon::Plus,
                                        FG,
                                        Action::Master(1),
                                        master < MASTER_LIMIT_DB,
                                        cx,
                                    )
                                    .size(px(28.))
                                    .bg(rgb(RAIL)),
                                ),
                        ),
                ),
        )
    }
}

impl Render for Meters {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        #[cfg(feature = "profiling")]
        crate::profile::METER_DRAWS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let [input, output, post] = self.peaks;
        row()
            .flex_1()
            .min_w_0()
            .gap_2()
            .child(
                col()
                    .flex_1()
                    .min_w_0()
                    .child(level_meter("IN", input, false))
                    .child(level_meter("OUT", output, self.limiting))
                    .child(level_meter("POST", post, self.limiting)),
            )
            .child(
                col()
                    .items_center()
                    .w(px(54.))
                    .child(mono("GR", 10., DIM))
                    .child(mono(
                        if self.last.is_some() {
                            format!("{:.1} dB", self.reduction)
                        } else {
                            "—".into()
                        },
                        11.,
                        if self.limiting { GOLD } else { DIM },
                    )),
            )
    }
}

impl Render for Tuner {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let zh = self.lang == Language::Chinese;
        let note = self.note.map(|n| Pitch {
            name: n.name().into(),
            hz: n.hz,
            cents: n.cents,
        });
        let status = match note.as_ref().map(Pitch::tuning) {
            _ if !self.live => {
                if zh {
                    "按空格开启监听，然后拨一根弦"
                } else {
                    "Press Space to monitor, then pluck one string"
                }
            }
            None => self.lang.tune_note(),
            Some(Tuning::Center) => {
                if zh {
                    "音准居中"
                } else {
                    "In tune"
                }
            }
            Some(Tuning::Flat) => {
                if zh {
                    "偏低 · 调高"
                } else {
                    "Flat · Tune up"
                }
            }
            Some(Tuning::Sharp) => {
                if zh {
                    "偏高 · 调低"
                } else {
                    "Sharp · Tune down"
                }
            }
        };
        col()
            .size_full()
            .py_4()
            .px_6()
            .child(
                row()
                    .justify_between()
                    .child(strong(
                        if zh {
                            "半音调音器"
                        } else {
                            "Chromatic tuner"
                        },
                        16.,
                        FG,
                    ))
                    .child(mono("A4 = 440 Hz", 12., DIM))
                    .child(label(
                        if zh {
                            "T   关闭调音器"
                        } else {
                            "T   Close tuner"
                        },
                        12.,
                        DIM,
                    )),
            )
            .child(tuner(note, status))
    }
}
