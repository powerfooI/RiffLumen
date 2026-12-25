use super::*;
use crate::rig::Calibration;
use rifflumen::editor::Global;
impl Studio {
    pub(super) fn settings_list(&self, cx: &mut Context<Self>) -> Div {
        let r = &self.rig;
        let h = &r.hub;
        let format = r.session.format();
        let delay = r.delay().map_or_else(
            || r.text("Not measured", "尚未测量").to_owned(),
            |d| format!("{d:.2} ms"),
        );
        col()
            .gap_2()
            .flex_shrink_0()
            .child(
                group(
                    Icon::Wave,
                    r.text("Audio", "音频"),
                    format!(
                        "{} Hz   /   {} {}   /   {delay}",
                        format.rate,
                        format.size,
                        r.text("frames", "帧")
                    ),
                    MINT,
                )
                .child(button(
                    "sound-check",
                    r.text("Sound check", "声音检查"),
                    MINT,
                    Action::Hub(Show(HubPanel::Setup)),
                    cx,
                ))
                .child(button(
                    "format",
                    r.text("Format", "格式"),
                    FG,
                    Action::Audio,
                    cx,
                ))
                .child(button(
                    "latency",
                    r.text("Latency", "延迟校准"),
                    FG,
                    Action::Hub(Show(HubPanel::Latency)),
                    cx,
                )),
            )
            .child(
                group(
                    Icon::Sliders,
                    r.text("Rig", "设备与音色"),
                    r.text(
                        "Input profiles and controls that follow you across presets",
                        "管理乐器档案与切换预设时保持不变的参数",
                    ),
                    GOLD,
                )
                .child(button(
                    "instruments",
                    r.text("Instruments", "乐器档案"),
                    FG,
                    Action::Instruments,
                    cx,
                ))
                .child(button(
                    "locks",
                    r.text("Global locks", "全局锁定"),
                    FG,
                    Action::Locks,
                    cx,
                )),
            )
            .child(
                group(
                    Icon::Language,
                    r.text("Interface", "界面"),
                    r.text(
                        "Language, control density and keyboard shortcuts",
                        "语言、控件密度与快捷键",
                    ),
                    LILAC,
                )
                .child(button(
                    "lang",
                    ui::shortcut(r.text("中文", "English"), "F6"),
                    FG,
                    Action::Language,
                    cx,
                ))
                .child(button(
                    "compact",
                    if h.prefs.compact {
                        r.text("Compact", "紧凑模式")
                    } else {
                        r.text("Auto size", "自适应")
                    },
                    if h.prefs.compact { LILAC } else { FG },
                    Action::Hub(Compact),
                    cx,
                ))
                .child(button(
                    "shortcuts",
                    ui::shortcut(r.text("Keys", "快捷键"), "F1"),
                    FG,
                    Action::Help,
                    cx,
                )),
            )
            .child(
                group(
                    Icon::Folder,
                    r.text("Storage", "存储"),
                    r.practice_home().display().to_string(),
                    BLUE,
                )
                .child(button(
                    "folder",
                    r.text("Library", "资料库"),
                    BLUE,
                    Action::Hub(Reveal(false)),
                    cx,
                ))
                .child(button(
                    "exports",
                    r.text("Exports", "导出目录"),
                    FG,
                    Action::Hub(Reveal(true)),
                    cx,
                )),
            )
            .child(
                group(
                    Icon::Refresh,
                    &format!("RiffLumen  {}", env!("CARGO_PKG_VERSION")),
                    if h.update.is_empty() {
                        r.text(
                            "Check GitHub for stable macOS releases",
                            "在 GitHub 检查 macOS 正式版",
                        )
                        .to_owned()
                    } else {
                        h.update.clone()
                    },
                    MINT,
                )
                .when_some(h.download.as_ref(), |v, url| {
                    v.child(button(
                        "download",
                        if url.ends_with(".dmg") {
                            r.text("Download", "下载更新")
                        } else {
                            r.text("Release page", "发行页面")
                        },
                        MINT,
                        Action::Hub(Download),
                        cx,
                    ))
                })
                .child(action_button(
                    "updates",
                    r.text("Check for updates", "检查更新"),
                    BLUE,
                    Action::Hub(Check),
                    !r.loading(),
                    cx,
                )),
            )
    }

    pub(super) fn sound_check(&self, cx: &mut Context<Self>) -> Div {
        let r = &self.rig;
        let s = &r.session;
        let live = s.is_monitoring();
        let mut routes = row().gap_2().flex_shrink_0();
        for input in [true, false] {
            let (dev, sel) = if input {
                (s.inputs(), s.input())
            } else {
                (s.outputs(), s.output())
            };
            let d = dev.get(sel.index);
            let title = d.map_or_else(
                || r.text("Select a device", "选择设备").into(),
                |d| d.name.clone(),
            );
            let channel = if input {
                sel.channel + 1
            } else {
                2 * sel.channel + 1
            };
            let detail = d.map_or_else(
                || r.text("No selection", "尚未选择").to_owned(),
                |d| {
                    format!(
                        "CH {channel:02}    /    {} {}    /    {} Hz",
                        d.channels,
                        r.text("channels", "通道"),
                        if s.has_audio_output() {
                            s.format().rate
                        } else {
                            d.discovered_rate
                        }
                    )
                },
            );
            routes = routes.child(
                col()
                    .min_w_0()
                    .flex_1()
                    .child(
                        group(
                            if input { Icon::Input } else { Icon::Speaker },
                            if input {
                                r.text("Input", "输入")
                            } else {
                                r.text("Output", "输出")
                            },
                            detail,
                            if input { MINT } else { BLUE },
                        )
                        .child(ui::button(
                            if input { "setup-in" } else { "setup-out" },
                            Icon::Down,
                            FG,
                            true,
                            cx.listener(move |s, _, _, cx| {
                                s.device_picker =
                                    Some(devices::DevicePicker::new(&s.rig.session, input));
                                cx.notify();
                            }),
                        )),
                    )
                    .child(
                        div()
                            .px_3()
                            .py_2()
                            .bg(rgb(WELL))
                            .rounded_md()
                            .child(ui::name(title, 13., FG)),
                    ),
            );
        }
        let ready = s.inputs().get(s.input().index).is_some()
            && s.outputs().get(s.output().index).is_some();
        let hint = match r.calibration {
            Calibration::Idle => r
                .text(
                    "Enable monitoring, then play at your loudest for 3 seconds.",
                    "开启监听后，按平时最大力度弹奏 3 秒。",
                )
                .into(),
            Calibration::Measuring => r.text("Listening for peaks…", "正在测量输入峰值…").into(),
            Calibration::Ready(report) => {
                if let Some(g) = report.input_db() {
                    format!(
                        "{:.1} dBFS   /   {} {g:+} dB",
                        report.dry_peak,
                        r.text("Suggested trim", "建议增益")
                    )
                } else if let Some(channel) = report
                    .detected
                    .filter(|&ch| ch as usize != s.input().channel + 1 && report.dry_peak < -50.)
                {
                    format!(
                        "{} CH {channel:02}  /  {}",
                        r.text("Signal on", "检测到信号"),
                        r.text("Check your input channel", "请核对输入通道")
                    )
                } else {
                    r.text(
                        "Check your channel and input level. Try again.",
                        "请检查通道和输入音量后重试。",
                    )
                    .into()
                }
            }
        };
        col()
            .gap_2()
            .flex_shrink_0()
            .child(
                row()
                    .gap_2()
                    .child(strong(
                        if r.hub.recovering() {
                            r.text("Reconnecting…", "正在重新查找设备…")
                        } else {
                            r.text("01   Interface and channels", "01   声卡与通道")
                        },
                        14.,
                        FG,
                    ))
                    .child(div().flex_1())
                    .child(button(
                        "audio-format",
                        format!("{} Hz  /  {}", s.format().rate, s.format().size),
                        DIM,
                        Action::Audio,
                        cx,
                    ))
                    .child(action_button(
                        "scan-devices",
                        r.text("Rescan", "刷新设备"),
                        BLUE,
                        Action::Hub(Scan),
                        !s.has_audio_output(),
                        cx,
                    )),
            )
            .child(routes)
            .child(
                group(
                    Icon::Speaker,
                    r.text("02   Monitor", "02   监听"),
                    r.text(
                        "Start with your speakers turned down. Check the IN meter below.",
                        "先调低音箱音量，拨弦并观察底部 IN 电平。",
                    ),
                    MINT,
                )
                .child(action_button(
                    "setup-listen",
                    ui::shortcut(
                        if live {
                            r.text("Stop", "停止")
                        } else {
                            r.text("Monitor", "监听")
                        },
                        "Space",
                    ),
                    MINT,
                    Action::Listen,
                    live || ready,
                    cx,
                )),
            )
            .child(
                group(
                    Icon::Meter,
                    r.text("03   Input trim", "03   输入增益"),
                    hint,
                    GOLD,
                )
                .child(action_button(
                    "test-input",
                    r.text("Measure", "测量"),
                    GOLD,
                    Action::Calibrate,
                    live && !matches!(r.calibration, Calibration::Measuring),
                    cx,
                ))
                .child(action_button(
                    "use-trim",
                    r.text("Apply trim", "应用增益"),
                    MINT,
                    Action::ApplyGain(Global::Input),
                    live && r.suggested_gain(Global::Input).is_some(),
                    cx,
                )),
            )
            .child(
                group(
                    Icon::Tune,
                    r.text("04   Play your tone", "04   试听音色"),
                    r.text(
                        "Play a phrase and switch bypass on and off to compare.",
                        "弹一段旋律，点按旁通，对比原声与当前音色。",
                    ),
                    LILAC,
                )
                .child(action_button(
                    "check-bypass",
                    ui::shortcut(
                        if s.bypassed() {
                            r.text("Enable FX", "开启效果")
                        } else {
                            r.text("Bypass", "旁通")
                        },
                        "B",
                    ),
                    LILAC,
                    Action::Bypass,
                    live,
                    cx,
                ))
                .child(button(
                    "finish",
                    r.text("Done", "完成"),
                    MINT,
                    Action::Back,
                    cx,
                )),
            )
    }

    pub(super) fn latency_page(&self, cx: &mut Context<Self>) -> Div {
        let r = &self.rig;
        let s = &r.session;
        let h = &r.hub;
        let text = r.delay().map_or_else(
            || {
                r.text("Not measured for this route", "当前通道组合尚未测量")
                    .into()
            },
            |d| format!("{d:.2} ms"),
        );
        let idle = !s.has_audio_output() && !r.loading() && !s.transport().decoding();
        let ready = idle
            && s.inputs().get(s.input().index).is_some()
            && s.outputs().get(s.output().index).is_some();
        let run = if h.probing {
            r.text("Measuring…", "正在测量…")
        } else if h.armed {
            r.text("Send test pulses", "发送测试脉冲")
        } else {
            r.text("Cable connected", "确认已连接")
        };
        let info = r.text(
            "New takes use this offset on export. Original files stay unchanged.",
            "新录音导出时将应用此补偿，原始录音保持不变。",
        );
        let warning = r.text(
            "Disconnect speakers and headphones. Turn off direct monitoring and phantom power.",
            "断开音箱和耳机，关闭硬件直通监听和幻象供电。",
        );
        let guide = r.text(
            "Plays three short pulses. Remove the cable before monitoring.",
            "将发出三次短脉冲。再次开启监听前务必拔掉回路线。",
        );
        let route = format!(
            "OUT {:02}   →   LINE IN {:02}    /    {} Hz    /    {}",
            s.output().channel * 2 + 1,
            s.input().channel + 1,
            s.format().rate,
            s.format().size
        );
        col()
            .gap_3()
            .flex_shrink_0()
            .child(group(Icon::Clock, &text, info, MINT).child(action_button(
                "forget",
                r.text("Clear", "清除"),
                DIM,
                Action::Hub(ClearDelay),
                r.delay().is_some(),
                cx,
            )))
            .child(
                group(
                    Icon::Muted,
                    r.text("01   Stop audio", "01   停止音频"),
                    warning,
                    RED,
                )
                .when(s.has_audio_output(), |v| {
                    v.child(button(
                        "halt",
                        r.text("Stop audio", "停止音频"),
                        RED,
                        if s.is_monitoring() {
                            Action::Listen
                        } else {
                            Action::PracticeCommand(crate::rig::Jam::Play(
                                rifflumen::session::Playback::Toggle,
                            ))
                        },
                        cx,
                    ))
                }),
            )
            .child(group(
                Icon::Swap,
                r.text("02   Connect a line cable", "02   连接回路线"),
                route,
                GOLD,
            ))
            .child(
                group(Icon::Wave, r.text("03   Measure", "03   测量"), guide, BLUE).child(
                    action_button(
                        "test-loop",
                        run,
                        if h.armed { RED } else { BLUE },
                        Action::Hub(if h.armed { Probe } else { Arm }),
                        ready,
                        cx,
                    ),
                ),
            )
            .when(h.loop_connected, |v| {
                v.child(
                    group(
                        Icon::Check,
                        r.text("04   Disconnect", "04   断开回路"),
                        r.text(
                            "Monitoring is locked while connected.",
                            "回路线连接时，监听已锁定。",
                        ),
                        MINT,
                    )
                    .child(action_button(
                        "unplugged",
                        r.text("Cable removed", "已拔掉回路线"),
                        MINT,
                        Action::Hub(Unplugged),
                        !r.loading(),
                        cx,
                    )),
                )
            })
    }
}
