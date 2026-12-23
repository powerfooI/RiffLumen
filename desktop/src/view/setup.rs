//! Session-wide settings. The saved preset always remains available underneath.
use super::*;
use rifflumen::dsp::locks::Lock;

impl Studio {
    fn lock_cards(&self, short: bool, cx: &mut Context<Self>) -> Div {
        let r = &self.rig;
        let locks = r.session.locks();
        let mut cards = row().flex_1().min_h_0().gap_3();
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
            let mut card = col()
                .h_full()
                .min_w_0()
                .flex_1()
                .rounded_xl()
                .bg(rgb(SURFACE))
                .border_1()
                .border_color(rgb(if active { color } else { EDGE }))
                .p(px(if short { 12. } else { 16. }))
                .gap(px(if short { 12. } else { 20. }))
                .child(
                    row()
                        .justify_between()
                        .child(mono(format!("0{}   {stage}", i + 1), 12., color))
                        .child(ui::switch(
                            ("hold", i),
                            active,
                            color,
                            cx.listener(move |s, _: &bool, _, cx| {
                                s.apply(Action::ToggleLock(key), cx)
                            }),
                        )),
                )
                .child(strong(title, 17., FG));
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
                card = card.child(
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
                );
            }
            cards = cards.child(card.child(div().flex_1()).child(mono(
                if active {
                    r.text("LOCKED", "已锁定")
                } else {
                    r.text("FOLLOW PRESET", "随预设切换")
                },
                11.,
                if active { color } else { DIM },
            )));
        }
        cards
    }

    pub(super) fn setup_page(&self, short: bool, cx: &mut Context<Self>) -> Div {
        let r = &self.rig;
        let tabs = [
            (
                Page::Locks,
                Action::Locks,
                r.text("Global locks", "全局锁定"),
            ),
            (
                Page::Instruments,
                Action::Instruments,
                r.text("Instruments", "乐器档案"),
            ),
            (
                Page::Audio,
                Action::Audio,
                r.text("Audio format", "音频格式"),
            ),
        ];
        let mut header = row().gap_2();
        for (i, (page, action, title)) in tabs.into_iter().enumerate() {
            let selected = r.page == page;
            header = header.child(
                button(
                    ("settings-tab", i),
                    title,
                    if selected { GOLD } else { SOFT },
                    action,
                    cx,
                )
                .bg(rgb(if selected { WARM } else { TILE })),
            );
        }
        header = header.child(div().flex_1());
        if r.page == Page::Locks {
            header = header.child(action_button(
                "unlock",
                r.text("Release all", "全部解锁"),
                GOLD,
                Action::UnlockAll,
                r.session.locks().count() > 0,
                cx,
            ));
        }
        let body = col()
            .flex_1()
            .min_h_0()
            .mx_5()
            .mb_4()
            .gap_3()
            .child(header.child(button(
                "close-setup",
                Icon::Close.before("Esc"),
                DIM,
                Action::Back,
                cx,
            )));
        if r.page == Page::Instruments {
            return body.child(self.instrument_page(short, cx));
        }
        if r.page == Page::Audio {
            return body.child(self.format_page(short, cx));
        }
        body.child(label(r.text("Keep these controls across presets and scenes. Locks replace matching pedals during monitoring only.","切换预设和场景时保留锁定值。锁定仅在监听时接管同类效果器，不会修改预设。"),13.,SOFT))
            .child(self.lock_cards(short,cx))
    }

    fn format_page(&self, short: bool, cx: &mut Context<Self>) -> Div {
        use crate::rig::format::{BUFFERS, RATES};
        let r = &self.rig;
        let format = r.proposed;
        let active = r.session.format();
        let issue = r.format_issue();
        let panel = || {
            col()
                .h_full()
                .min_w_0()
                .flex_1()
                .justify_between()
                .rounded_xl()
                .border_1()
                .border_color(rgb(EDGE))
                .bg(rgb(SURFACE))
                .p(px(if short { 16. } else { 22. }))
        };
        let mut rates = row().gap_2();
        let mut buffers = row().gap_2();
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
                .h(px(40.))
                .bg(rgb(if selected { WARM } else { TILE })),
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
        let current = format!("{} kHz  /  {} fr", active.rate as f32 / 1000., active.size);
        let budget = 1000. * format.size as f32 / format.rate as f32;
        let left = panel()
            .child(
                row()
                    .justify_between()
                    .child(strong(r.text("Audio engine", "音频引擎"), 18., FG))
                    .child(mono(current, 12., MINT)),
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
                        r.text("Buffer size · frames", "缓冲区 · 帧"),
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
            .child(strong(
                r.text("Processing time per block", "每个音频块的时间预算"),
                18.,
                FG,
            ))
            .child(
                col()
                    .gap_1()
                    .child(mono(format!("{budget:.2} ms"), 32., GOLD))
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
                            r.text("Apply", "应用"),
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
