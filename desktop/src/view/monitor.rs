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
        let (devices, sel) = devices::endpoints(&self.rig.session, input);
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
            .child(
                col()
                    .flex_1()
                    .min_w_0()
                    .child(
                        row()
                            .gap_2()
                            .child(mono(kind, 11., if input { MINT } else { BLUE }))
                            .child(mono(
                                if sel.pending() {
                                    "…".into()
                                } else {
                                    channels
                                },
                                11.,
                                DIM,
                            )),
                    )
                    .child(
                        ui::name(title.to_owned(), BODY, FG).font_weight(gpui::FontWeight::MEDIUM),
                    ),
            )
            .child(Icon::Down.draw(DIM))
            .when(self.show_hints(), |v| {
                v.tooltip(ui::tooltip(title.to_owned()))
            })
            .on_click(cx.listener(move |s, _, _, cx| {
                s.overlays.close_menus();
                s.device_picker = Some(devices::DevicePicker::new(&s.rig.session, input));
                cx.notify()
            }))
    }

    pub(super) fn header(&self, library_width: Pixels, cx: &mut Context<Self>) -> Div {
        let r = &self.rig;
        let live = r.session.is_monitoring();
        let available = live
            || r.page != Page::Hub(HubPanel::Setup)
            || r.sound_status() == crate::rig::Sound::Ready;
        let tune = r.page == Page::Tuner;
        let practice = r.page == Page::Practice;
        let reamp = r.session.transport().reamp() && r.playing();
        let space = r.text("Space", "空格");
        let name = if live {
            Icon::Stop.shortcut(r.text("Stop", "停止监听"), space)
        } else {
            Icon::Play.shortcut(r.text("Monitor", "开始监听"), space)
        };
        row()
            .size_full()
            .border_b_1()
            .border_color(rgb(EDGE))
            .bg(rgb(SURFACE))
            .pr_5()
            .child(
                row()
                    .gap_2()
                    .pl_5()
                    .w(library_width)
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
                                Icon::Stop.shortcut(r.text("Stop recording", "结束录音"), "R"),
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
                                ui::shortcut(r.text("Reamp", "干声重放"), "J")
                            } else {
                                ui::shortcut(r.text("Practice", "练习"), "J")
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
                            ui::shortcut(r.text("Tuner", "调音器"), "T"),
                            if tune { GOLD } else { FG },
                            Action::Tuner,
                            cx,
                        )
                        .h(px(36.))
                        .bg(rgb(if tune { WARM } else { TILE })),
                    )
                    .child(
                        action_button("start", name, BG, Action::Listen, available, cx)
                            .h(px(36.))
                            .when(available && self.show_hints(), |v| {
                                v.tooltip(ui::shortcut_tooltip(
                                    if live {
                                        r.text("Stop monitoring", "停止监听")
                                    } else {
                                        r.text("Start monitoring", "开始监听")
                                    },
                                    r.text("Space", "空格"),
                                ))
                            })
                            .w(px(140.))
                            .when(available, |v| v.bg(rgb(if live { MINT } else { GOLD }))),
                    ),
            )
    }

    pub(super) fn tuner_panel(&self, cx: &mut Context<Self>) -> Div {
        let r = &self.rig;
        let muted = r.session.muted();
        col()
            .size_full()
            .py_4()
            .px_6()
            .child(
                row()
                    .gap_4()
                    .child(strong(r.text("Chromatic tuner", "半音调音器"), 16., FG))
                    .child(mono("A4 = 440 Hz", 12., DIM))
                    .child(div().flex_1())
                    .child(
                        ui::shortcut_switch(
                            "tuner-mute",
                            ui::heading(
                                if muted { Icon::Muted } else { Icon::Speaker },
                                r.text("Mute output", "输出静音"),
                                if muted { RED } else { DIM },
                            ),
                            "M",
                            muted,
                            RED,
                            cx.listener(|s, _, _, cx| s.apply(Action::Mute, cx)),
                        )
                        .px_2()
                        .tooltip(ui::tooltip(r.text(
                            "Closing the tuner restores the previous mute setting",
                            "退出调音器后恢复原来的静音状态",
                        ))),
                    )
                    .child(button(
                        "close-tuner",
                        ui::shortcut(r.text("Close tuner", "关闭调音器"), "T"),
                        DIM,
                        Action::Tuner,
                        cx,
                    )),
            )
            .child(self.tuner.clone())
    }

    fn master_scrubber(&self, id: &'static str, cx: &mut Context<Self>) -> ui::ValueControl {
        let master = self.rig.session.master_db();
        let limit = MASTER_LIMIT_DB as i16;
        ui::scrubber(id)
            .range(-limit..=limit)
            .value(master as i16)
            .accent(if master > 0 { GOLD } else { BLUE })
            .on_gesture(cx.listener(|s, &active, _, cx| {
                s.master_dragging = active;
                cx.notify();
            }))
            .on_change(cx.listener(|s, &next, _, cx| {
                let delta = i32::from(next) - s.rig.session.master_db();
                s.apply(Action::Master(delta), cx);
            }))
    }

    pub(super) fn footer(&self, library_width: Pixels, cx: &mut Context<Self>) -> Div {
        let r = &self.rig;
        let session = &r.session;
        let master = session.master_db();
        let (status, color) = if session.is_monitoring() {
            ("LIVE", MINT)
        } else if session.is_playing() {
            ("PLAYBACK", BLUE)
        } else {
            ("STOPPED", SOFT)
        };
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
                        .when(self.show_hints(), |v| {
                            v.tooltip(ui::shortcut_tooltip(
                                r.text("Studio settings", "工作室设置"),
                                "F4",
                            ))
                        })
                        .cursor_pointer()
                        .hover(|s| s.bg(rgb(TILE)))
                        .on_click(cx.listener(|s, _, _, cx| s.apply(Action::StudioSettings, cx)))
                        .w(library_width)
                        .h_full()
                        .justify_center()
                        .border_r_1()
                        .border_color(rgb(LINE))
                        .px_4()
                        .flex_shrink_0()
                        .gap_1()
                        .child(
                            row()
                                .gap_2()
                                .child(div().size(px(7.)).rounded_full().bg(rgb(color)))
                                .child(mono(status, 11., color)),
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
                                bank.entries()[i].name.clone()
                            } else if n > 0 {
                                format!("{} ({n})", r.text("Locked", "已锁定"))
                            } else {
                                r.text("Studio", "设置").into()
                            };
                            row()
                                .gap_2()
                                .child(Icon::Sliders.draw(DIM))
                                .child(
                                    ui::name(
                                        title.clone(),
                                        12.,
                                        if n > 0
                                            || matches!(
                                                r.page,
                                                Page::Locks
                                                    | Page::Audio
                                                    | Page::Instruments
                                                    | Page::Hub(
                                                        HubPanel::Settings
                                                            | HubPanel::Latency
                                                            | HubPanel::Setup
                                                    )
                                            )
                                        {
                                            GOLD
                                        } else {
                                            BLUE
                                        },
                                    )
                                    .id("studio-name")
                                    .when(
                                        self.show_hints(),
                                        |v| {
                                            v.tooltip(ui::shortcut_tooltip(
                                                format!(
                                                    "{}   /   {title}",
                                                    r.text("Studio", "工作室设置")
                                                ),
                                                "F4",
                                            ))
                                        },
                                    ),
                                )
                                .child(ui::keycap("F4"))
                        }),
                )
                .child(
                    row()
                        .id("diagnostics")
                        .when(self.show_hints(), |v| {
                            v.tooltip(ui::tooltip(r.text(
                                "Level calibration and audio performance",
                                "电平校准与音频性能",
                            )))
                        })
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
                                .child(label(r.text("Levels", "电平诊断"), 12., tint))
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
                                if r.page == Page::Practice {
                                    Icon::Bypass.before(r.text("Bypass", "旁通"))
                                } else {
                                    Icon::Bypass.shortcut(r.text("Bypass", "旁通"), "B")
                                },
                                if session.bypassed() { GOLD } else { SILVER },
                                Action::Bypass,
                                cx,
                            )
                            .px_2()
                            .bg(rgb(if session.bypassed() { WARM } else { WELL }))
                            .when(r.page != Page::Practice, |v| {
                                v.tooltip(ui::shortcut_tooltip(
                                    r.text("Bypass effects", "旁通效果链"),
                                    "B",
                                ))
                            }),
                        )
                        .child(
                            button(
                                "mute",
                                Icon::Muted.shortcut(r.text("Mute", "静音"), "M"),
                                if session.muted() { RED } else { SILVER },
                                Action::Mute,
                                cx,
                            )
                            .px_2()
                            .bg(rgb(if session.muted() { DANGER_BG } else { WELL }))
                            .tooltip(ui::shortcut_tooltip(
                                if session.muted() {
                                    r.text("Unmute output", "取消静音")
                                } else {
                                    r.text("Mute output", "输出静音")
                                },
                                "M",
                            )),
                        ),
                )
                .child(div().h(px(32.)).w(px(1.)).bg(rgb(EDGE)))
                .child(
                    row()
                        .id("master-volume")
                        .relative()
                        .h_full()
                        .on_hover(cx.listener(|s, &inside, _, cx| {
                            s.master_hovered = inside;
                            cx.notify();
                        }))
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
                                    .bg(rgb(RAIL))
                                    .tooltip(
                                        ui::shortcut_tooltip(
                                            r.text("Lower master", "降低总音量"),
                                            "−",
                                        ),
                                    ),
                                )
                                .child(
                                    col().w(px(62.)).child(
                                        self.master_scrubber("master-readout", cx)
                                            .accent(if master > 0 { GOLD } else { FG })
                                            .display(format!("{master:+} dB")),
                                    ),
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
                                    .bg(rgb(RAIL))
                                    .tooltip(
                                        ui::shortcut_tooltip(
                                            r.text("Raise master", "提高总音量"),
                                            "+",
                                        ),
                                    ),
                                ),
                        )
                        .when(self.master_hovered || self.master_dragging, |v| {
                            v.child(
                                div()
                                    .absolute()
                                    .bottom(px(1.))
                                    .left_0()
                                    .right_0()
                                    .child(self.master_scrubber("master-track", cx)),
                            )
                        }),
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
                    "偏低，调高"
                } else {
                    "Flat, tune up"
                }
            }
            Some(Tuning::Sharp) => {
                if zh {
                    "偏高，调低"
                } else {
                    "Sharp, tune down"
                }
            }
        };
        tuner(note, status)
    }
}
