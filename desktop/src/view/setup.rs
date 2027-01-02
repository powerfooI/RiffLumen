//! Session-wide settings. The saved preset always remains available underneath.
use super::*;
use rifflumen::dsp::locks::Lock;

impl Studio {
    fn lock_cards(&self, short: bool, cx: &mut Context<Self>) -> Div {
        let r = &self.rig;
        let locks = r.session.locks();
        let mut cards = ui::panel().flex_1().min_h_0().overflow_hidden();
        for (i, key) in Lock::ALL.into_iter().enumerate() {
            let (title, stage, color) = match key {
                Lock::Input => (r.text("Input trim", "输入增益"), "IN", MINT),
                Lock::Gate => (r.text("Noise gate", "噪声门"), "PRE", BLUE),
                Lock::Transpose => (r.text("Transpose", "移调"), "PRE", GOLD),
                Lock::Doubler => (r.text("Doubler", "双轨"), "POST", LILAC),
            };
            let held = locks.get(key);
            let active = held.is_some();
            let values = held.unwrap_or_else(|| key.source(r.session.board()));
            let icon = match key {
                Lock::Input => Icon::Input,
                Lock::Gate => Icon::Gate,
                Lock::Transpose => Icon::Tune,
                Lock::Doubler => Icon::Double,
            };
            let mut controls = row()
                .flex_1()
                .min_w_0()
                .gap(px(if short { 18. } else { 26. }));
            for (j, spec) in key.parameters().iter().enumerate() {
                let name = match spec.name {
                    "Input" => r.text("Trim", "增益"),
                    "Threshold" => r.text("Threshold", "阈值"),
                    "Release" => r.text("Release", "释放"),
                    "Range" => r.text("Range", "衰减"),
                    "Shift" => r.text("Shift", "半音"),
                    "Width" => r.text("Width", "宽度"),
                    _ => r.text("Mix", "混合"),
                };
                controls = controls.child(
                    col().flex_1().min_w_0().max_w(px(260.)).child(
                        ui::slider(("held", i * 3 + j))
                            .label(name)
                            .range(spec.min..=spec.max)
                            .step(spec.step)
                            .value(values[j])
                            .default_value(if key == Lock::Transpose && j == 0 {
                                0
                            } else {
                                spec.default
                            })
                            .display(format!("{} {}", values[j], spec.unit))
                            .accent(color)
                            .disabled(!active)
                            .on_change(cx.listener(move |s, &v, _, cx| {
                                s.apply(Action::LockValue(key, j, v), cx)
                            })),
                    ),
                );
            }
            let left = row()
                .w(px(151.))
                .gap_3()
                .flex_shrink_0()
                .child(ui::emblem(icon, color))
                .child(
                    col().gap_1().child(strong(title, 14., FG)).child(
                        row()
                            .gap_2()
                            .child(mono(format!("{:02}", i + 1), 11., SOFT))
                            .child(mono(stage, 11., DIM)),
                    ),
                );
            let lock = col()
                .w(px(94.))
                .items_end()
                .gap_1()
                .child(ui::switch(
                    ("hold", i),
                    active,
                    color,
                    cx.listener(move |s, _: &bool, _, cx| s.apply(Action::ToggleLock(key), cx)),
                ))
                .child(label(
                    if active {
                        r.text("Locked", "已锁定")
                    } else {
                        r.text("Follow preset", "随预设切换")
                    },
                    11.,
                    if active { color } else { DIM },
                ));
            cards = cards.child(
                row()
                    .flex_1()
                    .px_5()
                    .gap_4()
                    .when(i != 0, |v| v.border_t_1().border_color(rgb(LINE)))
                    .when(active, |v| v.bg(rgb(RAISED)))
                    .child(left)
                    .child(div().h(px(38.)).w(px(1.)).bg(rgb(EDGE)))
                    .child(controls)
                    .child(lock),
            );
        }
        cards
    }

    pub(super) fn settings_header(&self, cx: &mut Context<Self>) -> Div {
        let r = &self.rig;
        let tabs = [
            (
                Page::Hub(HubPanel::Setup),
                Action::Hub(Command::Show(HubPanel::Setup)),
                r.text("Sound check", "声音检查"),
            ),
            (
                Page::Audio,
                Action::Audio,
                r.text("Audio format", "音频格式"),
            ),
            (
                Page::Hub(HubPanel::Latency),
                Action::Hub(Command::Show(HubPanel::Latency)),
                r.text("Latency", "延迟校准"),
            ),
            (
                Page::Instruments,
                Action::Instruments,
                r.text("Instruments", "乐器档案"),
            ),
            (
                Page::Locks,
                Action::Locks,
                r.text("Global locks", "全局锁定"),
            ),
        ];
        let mut section = ui::segments().flex_1().bg(rgb(SURFACE));
        for (i, (page, action, title)) in tabs.into_iter().enumerate() {
            let selected = r.page == page;
            section = section.child(
                ui::button(
                    ("settings-tab", i),
                    title,
                    if selected { FG } else { DIM },
                    true,
                    cx.listener(move |s, _, _, cx| {
                        // Reselecting Audio would reset the pending sample rate and buffer size.
                        if !selected {
                            s.apply(action, cx);
                        }
                    }),
                )
                .flex_1()
                .px_0()
                .h(px(28.))
                .bg(rgb(if selected { EDGE } else { SURFACE })),
            );
        }
        row()
            .h(px(40.))
            .flex_shrink_0()
            .gap_3()
            .child(
                button(
                    "go-settings",
                    Icon::Left.shortcut(r.text("Studio settings", "工作室设置"), "Esc"),
                    BLUE,
                    Action::Back,
                    cx,
                )
                .px_2()
                .bg(gpui::transparent_black()),
            )
            .child(section)
            .child(self.toolbar_button(
                "close-setup",
                Icon::Close,
                Action::StudioSettings,
                r.text("Close settings", "关闭设置"),
                Some("F4"),
                cx,
            ))
    }

    pub(super) fn setup_page(&self, short: bool, cx: &mut Context<Self>) -> Div {
        let r = &self.rig;
        let body = col()
            .flex_1()
            .min_h_0()
            .mx_5()
            .mb_4()
            .gap_3()
            .child(self.settings_header(cx));
        if r.page == Page::Instruments {
            return body.child(self.instrument_page(short, cx));
        }
        if r.page == Page::Audio {
            return body.child(self.format_page(short, cx));
        }
        let hint = r.text(
            "Keep these settings across presets and scenes. Locks override matching pedals during monitoring only.",
            "切换预设和场景时保留锁定值。锁定仅在监听时接管同类效果器，不会修改预设。",
        );
        body.child(
            row()
                .gap_3()
                .child(ui::name_block(hint, BODY, DIM).flex_1())
                .child(action_button(
                    "unlock",
                    r.text("Release all", "全部解锁"),
                    GOLD,
                    Action::UnlockAll,
                    r.session.locks().count() > 0,
                    cx,
                )),
        )
        .child(self.lock_cards(short, cx))
    }

    fn format_page(&self, short: bool, cx: &mut Context<Self>) -> Div {
        use crate::rig::format::{BUFFERS, RATES};
        let r = &self.rig;
        let format = r.proposed;
        let active = r.session.format();
        let issue = r.format_issue();
        let panel = || {
            ui::panel()
                .h_full()
                .min_w_0()
                .flex_1()
                .justify_between()
                .p(px(if short { 16. } else { 22. }))
        };
        let mut rates = ui::segments();
        let mut buffers = ui::segments();
        for (i, rate) in RATES.into_iter().enumerate() {
            let selected = rate == format.rate;
            rates = rates.child(
                button(
                    ("rate", i),
                    format!("{} kHz", rate as f32 / 1000.),
                    if selected { MINT } else { SOFT },
                    Action::DraftFormat(rifflumen::Format { rate, ..format }),
                    cx,
                )
                .flex_1()
                .h(px(40.))
                .bg(rgb(if selected { 0x183930 } else { TILE })),
            );
        }
        for (i, size) in BUFFERS.into_iter().enumerate() {
            let selected = size == format.size;
            buffers = buffers.child(
                button(
                    ("frames", i),
                    size.to_string(),
                    if selected { GOLD } else { SOFT },
                    Action::DraftFormat(rifflumen::Format { size, ..format }),
                    cx,
                )
                .flex_1()
                .h(px(36.))
                .bg(rgb(if selected { EDGE } else { WELL })),
            );
        }
        let sides = ["IN", "OUT"];
        let mut devices = col().gap_3();
        for (side, status) in sides.into_iter().zip(r.format_support()) {
            let (text, color) = match status {
                None => (r.text("Verify on start", "启动时确认"), SOFT),
                Some(true) => (r.text("In range", "在支持范围内"), MINT),
                Some(false) => (r.text("Unsupported", "不支持"), RED),
            };
            devices = devices.child(
                row()
                    .justify_between()
                    .child(mono(side, 13., DIM))
                    .child(label(text, 14., color)),
            );
        }

        let budget = 1000. * format.size as f32 / format.rate as f32;
        let left = panel()
            .child(
                row()
                    .justify_between()
                    .child(ui::heading(
                        Icon::Wave,
                        r.text("Audio engine", "音频引擎"),
                        MINT,
                    ))
                    .child(self.audio_format(active, 12., MINT)),
            )
            .child(
                col()
                    .gap_3()
                    .child(label(r.text("Sample rate", "采样率"), 14., SOFT))
                    .child(rates),
            )
            .child(
                col()
                    .gap_3()
                    .child(label(
                        r.text("Buffer size (frames)", "缓冲区（帧）"),
                        14.,
                        SOFT,
                    ))
                    .child(buffers),
            )
            .child(label(
                r.text(
                    "If you hear clicks, try a larger buffer.",
                    "若出现爆音，请尝试更大的缓冲区。",
                ),
                13.,
                DIM,
            ));
        let right = panel()
            .child(ui::heading(
                Icon::Clock,
                r.text("Processing time per block", "每个音频块的时间预算"),
                GOLD,
            ))
            .child(
                col()
                    .gap_1()
                    .child(mono(format!("{budget:.2} ms"), 29., GOLD))
                    .child(label(
                        r.text("Device latency is additional.", "设备延迟另计。"),
                        13.,
                        DIM,
                    )),
            )
            .child(devices)
            .child(
                row()
                    .gap_2()
                    .child(button(
                        "default-format",
                        r.text("Defaults", "默认值"),
                        SOFT,
                        Action::DraftFormat(crate::rig::FORMAT),
                        cx,
                    ))
                    .child(
                        action_button(
                            "apply-format",
                            if r.session.has_audio_output() {
                                r.text("Stop & apply", "停止并应用")
                            } else {
                                r.text("Apply", "应用")
                            },
                            MINT,
                            Action::ApplyFormat,
                            issue.is_none() && format != active && !r.loading(),
                            cx,
                        )
                        .flex_1(),
                    ),
            );
        col().flex_1().min_h_0().gap_3()
            .child(label(issue.unwrap_or_else(||r.text("Check both devices and the active model before starting. Esc discards unapplied choices.","启动前请检查输入、输出设备及当前模型。按 Esc 放弃未应用的更改。")),13.,if issue.is_some(){GOLD}else{SOFT}))
            .child(row().flex_1().min_h_0().gap_3().child(left).child(right))
    }
}
