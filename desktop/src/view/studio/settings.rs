use super::*;
use crate::rig::{Calibration, Sound};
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
                group_with_detail(
                    Icon::Wave,
                    r.text("Audio", "音频"),
                    row()
                        .gap_4()
                        .child(self.audio_format(format, 12., SILVER))
                        .child(
                            row()
                                .gap_1p5()
                                .child(label(r.text("Latency", "延迟"), 12., DIM))
                                .child(label(delay, 12., SILVER)),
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

    pub(super) fn sound_check(&self, short: bool, cx: &mut Context<Self>) -> Div {
        let r = &self.rig;
        let s = &r.session;
        let live = s.is_monitoring();
        let sound = r.sound_status();
        let (label, advice, tint) = match sound {
            Sound::Disconnected => (
                r.text("Route unavailable", "原设备不可用"),
                r.text(
                    "Check your devices and sample rate, then click Rescan.",
                    "请核对声卡连接与采样率，再点击「刷新设备」。",
                ),
                GOLD,
            ),
            Sound::Recovering => (
                r.text("Reconnecting", "正在重连"),
                r.text(
                    "Check the interface cable and sample rate. Audio stays stopped.",
                    "请检查声卡连接和采样率，找回后需手动恢复播放或监听。",
                ),
                GOLD,
            ),
            Sound::Input if s.inputs().is_empty() => (
                r.text("No input found", "未发现输入设备"),
                r.text(
                    "Connect an audio interface, then click Rescan.",
                    "请接入声卡，点击「刷新设备」，再选择吉他接入的通道。",
                ),
                GOLD,
            ),
            Sound::Input => (
                r.text("Choose input", "选择输入"),
                r.text(
                    "Choose your interface and the channel your guitar is plugged into.",
                    "在下方选择声卡和吉他接入的通道。",
                ),
                BLUE,
            ),
            Sound::Output => (
                r.text("Choose output", "选择输出"),
                r.text(
                    "Select the output for your headphones or speakers. Rescan if missing.",
                    "请选择耳机或音箱连接的输出通道，找不到时请刷新设备。",
                ),
                BLUE,
            ),
            Sound::Format => (
                r.text("Check format", "格式不兼容"),
                r.text(
                    "Choose a sample rate and buffer supported by both devices.",
                    "点击下方音频格式，选择两台设备都支持的采样率与缓冲区。",
                ),
                GOLD,
            ),
            Sound::Ready => (
                r.text("Ready", "可以开始监听"),
                r.text(
                    "Turn your speakers down, press Space and play a note.",
                    "先调低音箱音量，按空格开启监听，再拨弦。",
                ),
                BLUE,
            ),
            Sound::Muted => (
                r.text("Muted", "已静音"),
                r.text(
                    "Lower your listening volume before unmuting.",
                    "请先调低监听音量，再取消静音。",
                ),
                GOLD,
            ),
            Sound::Hot => (
                r.text("Near clipping", "接近削波"),
                r.text(
                    "Lower the interface input gain, then play your hardest note again.",
                    "调低声卡输入增益，再用最大力度拨弦。",
                ),
                RED,
            ),
            Sound::Weak => (
                r.text("Low input", "输入偏弱"),
                r.text(
                    "Check the guitar volume and Hi-Z switch. Measure three seconds below.",
                    "检查琴的音量和 Hi-Z 开关，再测量三秒。",
                ),
                GOLD,
            ),
            Sound::Quiet => (
                r.text("Waiting for input", "等待输入信号"),
                r.text(
                    "Play a note. If IN stays dark, check the input channel, cable and gain.",
                    "请拨弦。若 IN 电平没有变化，请检查输入通道、琴线与声卡增益。",
                ),
                BLUE,
            ),
            Sound::Blocked => (
                r.text("No output", "有输入，无输出"),
                r.text(
                    "Try bypass (B), then check the gate and master volume.",
                    "按 B 旁通效果链，检查噪声门和总音量。",
                ),
                GOLD,
            ),
            Sound::Limiting => (
                r.text("Limiting", "正在限幅"),
                r.text(
                    "Turn down Master until gain reduction (GR) returns to zero.",
                    "调低总音量，直到 GR 回到 0 dB。",
                ),
                GOLD,
            ),
            Sound::Bypass => (
                r.text("Bypassed", "效果已旁通"),
                r.text(
                    "Press B to hear the selected tone.",
                    "按 B 恢复效果链，试听当前音色。",
                ),
                BLUE,
            ),
            Sound::Signal => (
                r.text("Signal present", "输入输出有信号"),
                r.text(
                    "Still silent? Check the output pair and headphone or speaker level.",
                    "仍然听不到声音？请检查输出通道与耳机或音箱音量。",
                ),
                MINT,
            ),
        };
        let mut routes = row().gap_2().flex_shrink_0();
        for input in [true, false] {
            let (dev, sel) = devices::endpoints(s, input);
            let d = dev.get(sel.index);
            let direction = if input {
                r.text("Input", "输入")
            } else {
                r.text("Output", "输出")
            };
            let title = d.map_or_else(
                || direction.to_owned(),
                |d| format!("{direction}    {}", d.name),
            );
            let detail = d.map_or_else(
                || {
                    if input {
                        r.text("Select your instrument channel", "选择吉他接入的通道")
                    } else {
                        r.text("Select headphones or speakers", "选择耳机或音箱的输出通道")
                    }
                    .to_owned()
                },
                |d| {
                    format!(
                        "{}    {} {}    {} Hz",
                        monitor::channel_label(input, sel.channel, d.channels),
                        d.channels,
                        r.text("channels", "通道"),
                        if live || (!input && s.has_audio_output()) {
                            s.format().rate
                        } else {
                            d.discovered_rate
                        }
                    )
                },
            );
            routes = routes.child(
                col().min_w_0().flex_1().child(
                    group(
                        if input { Icon::Input } else { Icon::Speaker },
                        &title,
                        detail,
                        if input { MINT } else { BLUE },
                    )
                    .when(short, |v| v.py_2())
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
                ),
            );
        }
        let ready = sound == Sound::Ready;
        let hint = match r.calibration {
            Calibration::Idle => r
                .text(
                    "Enable monitoring, then play at your loudest for 3 seconds.",
                    "开启监听后，按平时最大力度弹奏 3 秒。",
                )
                .into(),
            Calibration::Measuring => r.text("Listening for peaks…", "正在测量输入峰值…").into(),
            Calibration::Ready(report) => {
                if report.dry_peak >= -0.2 {
                    r.text(
                        "Lower the interface gain and measure again.",
                        "请调低声卡输入增益，再次测量。",
                    )
                    .into()
                } else if let Some(g) = report.input_db() {
                    format!(
                        "{:.1} dBFS    {} {g:+} dB",
                        report.dry_peak,
                        r.text("Suggested trim", "建议增益")
                    )
                } else if let Some(channel) = report
                    .detected
                    .filter(|&ch| ch as usize != s.input().channel + 1 && report.dry_peak < -50.)
                {
                    format!(
                        "{} CH {channel:02}    {}",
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
            .when(short, |v| v.gap_1())
            .flex_shrink_0()
            .child(
                row()
                    .flex_shrink_0()
                    .gap_3()
                    .px_3()
                    .py_2()
                    .rounded_lg()
                    .bg(rgb(match tint {
                        RED => 0x412a2e,
                        GOLD => 0x332b21,
                        MINT => 0x19332e,
                        _ => 0x1b2938,
                    }))
                    .child(strong(label, 13., tint))
                    .child(
                        div()
                            .min_w_0()
                            .flex_1()
                            .child(ui::name_block(advice, 13., FG)),
                    )
                    .when(sound == Sound::Muted, |v| {
                        v.child(button(
                            "setup-unmute",
                            ui::shortcut(r.text("Unmute", "取消静音"), "M"),
                            GOLD,
                            Action::Mute,
                            cx,
                        ))
                    }),
            )
            .child(
                row()
                    .gap_2()
                    .child(strong(
                        r.text("01   Interface and channels", "01   声卡与通道"),
                        14.,
                        FG,
                    ))
                    .child(div().flex_1())
                    .when_some(r.recommended_format(), |v,f|v.child(ui::name(
                        format!("{}  {} Hz    {} {}", r.text("Suggested", "推荐"), f.rate, f.size, r.text("fr", "帧")),12.,DIM)))
                    .child(button(
                        "audio-format",
                        format!("{} Hz    {} {}", s.format().rate, s.format().size, r.text("fr", "帧")),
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
                    r.text("02   Check output", "02   试听与监听"),
                    if live { r.text("Play a note. IN is your instrument, POST is the final output.", "拨弦时观察底部电平，IN 是输入，POST 是限幅后的输出。") }
                    else if s.outputs().get(s.output().index).is_some_and(|d|s.output().channel*2+1==d.channels) {
                        r.text("Lower the volume. Test plays one soft tone.", "调低音量，测试时会听到一声轻响。")
                    } else {r.text("Lower the volume. Test plays left, then right.", "调低音量，测试音先左后右。")},
                    MINT,
                )
                .when(short, |v| v.py_2())
                .when(!live, |v|v.child(action_button(
                    "setup-test-output",r.text("Test output","测试输出"),BLUE,Action::Hub(TestOutput),r.can_check_output(),cx,
                )))
                .child(action_button(
                    "setup-listen",
                    ui::shortcut(
                        if live {
                            r.text("Stop", "停止")
                        } else {
                            r.text("Monitor", "监听")
                        },
                        r.text("Space", "空格"),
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
                .when(short, |v| v.py_2())
                .child(action_button(
                    "test-input",
                    r.text("Measure 3 s", "测量 3 秒"),
                    GOLD,
                    Action::Calibrate,
                    live && !matches!(r.calibration, Calibration::Measuring),
                    cx,
                ))
                .when_some(r.detected_input(), |v,ch|v.child(button(
                    "detected-in", format!("{} CH {:02}",r.text("Use","使用"),ch+1), MINT, Action::Route(true,s.input().index,ch),cx,
                )))
                .when(r.detected_input().is_none(), |v|v.child(action_button(
                    "use-trim",
                    r.text("Apply trim", "应用增益"),
                    MINT,
                    Action::ApplyGain(Global::Input),
                    live && r.suggested_gain(Global::Input).is_some() && !matches!(r.calibration,Calibration::Ready(report) if report.dry_peak>=-0.2),
                    cx,
                ))),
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
                .when(short, |v| v.py_2())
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
                    r.text("Pedalboard", "进入效果链"),
                    MINT,
                    Action::StudioSettings,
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
            "OUT {:02}   →   LINE IN {:02}      {} Hz    {} {}",
            s.output().channel * 2 + 1,
            s.input().channel + 1,
            s.format().rate,
            s.format().size,
            r.text("frames", "帧")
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
