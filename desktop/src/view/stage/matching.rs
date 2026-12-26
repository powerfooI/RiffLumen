//! Analyze two recordings off the audio thread and review a reversible edit.
use super::*;
use crate::rig::MatchMode;
use gpui::PathPromptOptions;
use rifflumen::{audio::reference::Progress, tone_match::Report};

impl Studio {
    fn choose_match_file(&mut self, target: bool, cx: &mut Context<Self>) {
        if self.rig.loading() {
            return;
        }
        let paths = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some(
                if target {
                    self.rig.text("Open reference WAV", "打开目标 WAV")
                } else {
                    self.rig.text("Open dry WAV", "打开干声 WAV")
                }
                .into(),
            ),
        });
        cx.spawn(async move |this, cx| {
            let Ok(result) = paths.await else { return };
            let _ = this.update(cx, |s, cx| match result {
                Ok(Some(paths)) => {
                    if let Some(path) = paths.into_iter().next() {
                        s.rig.match_file(target, path);
                        s.sync(cx);
                    }
                }
                Err(e) => s.report(e.as_ref(), cx),
                Ok(None) => {}
            });
        })
        .detach();
    }

    fn match_input(&self, target: bool, short: bool, cx: &mut Context<Self>) -> Div {
        let r = &self.rig;
        let (name, path, tint) = if target {
            (
                r.text("02    Target recording", "02    目标录音"),
                &r.matching.target,
                LILAC,
            )
        } else {
            (
                r.text("01    Dry performance", "01    干声录音"),
                &r.matching.dry,
                BLUE,
            )
        };
        let file = path
            .as_ref()
            .and_then(|p| p.file_name())
            .map(|p| p.to_string_lossy().into_owned())
            .unwrap_or_else(|| r.text("Choose a WAV file", "请选择 WAV 文件").into());
        row()
            .flex_1()
            .min_w_0()
            .rounded_lg()
            .bg(rgb(SURFACE))
            .px_4()
            .gap_2()
            .h(px(if short { 62. } else { 78. }))
            .child(
                col()
                    .flex_1()
                    .min_w_0()
                    .gap_1()
                    .child(label(name, 12., tint))
                    .child(ui::name(file, 14., FG).font_weight(gpui::FontWeight::SEMIBOLD)),
            )
            .child(ui::button(
                ("choose-match", usize::from(target)),
                r.text("Open…", "选择…"),
                tint,
                !r.loading(),
                cx.listener(move |s, _, _, cx| s.choose_match_file(target, cx)),
            ))
    }

    fn match_sources(&self, cx: &mut Context<Self>) -> Div {
        let r = &self.rig;
        let mut modes = row().rounded_lg().bg(rgb(WELL)).p_1().gap_1();
        for (i, (mode, name)) in [
            (MatchMode::Eq, r.text("EQ only", "仅匹配 EQ")),
            (MatchMode::Reference, r.text("WAV calibration", "WAV 校准")),
            (MatchMode::Usb, r.text("USB capture", "USB 同录")),
        ]
        .into_iter()
        .enumerate()
        {
            let on = r.matching.mode == mode;
            modes = modes.child(
                action_button(
                    ("match-source", i),
                    name,
                    if on { MINT } else { DIM },
                    Action::Stage(Cue::MatchSource(mode)),
                    !r.loading(),
                    cx,
                )
                .h(px(26.))
                .bg(rgb(if on { EDGE } else { WELL })),
            );
        }
        let rejected = r
            .match_report()
            .and_then(|m| m.validation.as_ref())
            .is_some_and(|v| v.rejected);
        let info = match r.matching.mode {
            MatchMode::Eq => r.text("4-band EQ and level", "四段均衡与电平"),
            _ if rejected => r.text(
                "Trial declined / Original kept",
                "校正未采用 / 已保留原音色",
            ),
            MatchMode::Reference | MatchMode::Usb if r.match_report().is_some() => {
                r.text("Checked on the final 40%", "以下结果来自后 40% 验证段")
            }
            MatchMode::Reference => r.text("Drive, EQ and level", "输入增益、均衡与电平"),
            MatchMode::Usb => r.text("In memory only", "只在内存分析，不保存录音"),
        };
        row().justify_between().child(modes).child(label(
            info,
            12.,
            if rejected { GOLD } else { DIM },
        ))
    }

    fn usb_sources(&self, short: bool, cx: &mut Context<Self>) -> Div {
        let r = &self.rig;
        let input = r.session.input();
        let name = r
            .session
            .inputs()
            .get(input.index)
            .map(|d| d.name.clone())
            .unwrap_or_else(|| r.text("No input", "未选择输入设备").into());
        let channels = r.reference_channels();
        let wet = channels
            .map(|ch| format!("CH {:02}–{:02}", ch.left + 1, ch.right + 1))
            .unwrap_or_else(|| "—".into());
        row()
            .gap_3()
            .rounded_lg()
            .h(px(if short { 62. } else { 78. }))
            .bg(rgb(SURFACE))
            .px_4()
            .child(
                col()
                    .gap_1()
                    .min_w_0()
                    .flex_1()
                    .child(label(r.text("Input device", "输入设备"), 12., DIM))
                    .child(ui::name(name, 14., FG)),
            )
            .child(
                col()
                    .gap_1()
                    .w(px(110.))
                    .child(label(r.text("Dry input", "干声输入"), 12., BLUE))
                    .child(mono(
                        if channels.is_some() {
                            format!("CH {:02}", input.channel + 1)
                        } else {
                            "—".into()
                        },
                        14.,
                        FG,
                    )),
            )
            .child(
                col()
                    .gap_1()
                    .w(px(110.))
                    .child(label(r.text("Stereo target", "硬件效果声"), 12., LILAC))
                    .child(mono(wet, 14., FG)),
            )
            .when(r.can_change_pair(), |v| {
                v.child(action_button(
                    "reference-pair",
                    r.text("Next pair", "切换通道组"),
                    LILAC,
                    Action::Stage(Cue::NextReferencePair),
                    !r.loading(),
                    cx,
                ))
            })
    }

    fn capture_panel(&self) -> Div {
        let r = &self.rig;
        let (title, detail) = match r.matching.progress {
            Some(Progress::Waiting) => (
                r.text("Play to start", "请拨弦，自动开始采集").to_owned(),
                r.text(
                    "Waiting up to 60 s for the first pluck",
                    "最多等待 60 秒，第一下拨弦触发采集",
                ),
            ),
            Some(Progress::Recording(n)) => (
                format!("{}    {n} s", r.text("Recording", "采集中")),
                if n <= 6 {
                    r.text(
                        "Play a note, then mute the strings for half a second",
                        "拨弦后轻触琴弦止音，停半秒让回声响完",
                    )
                } else {
                    r.text("Alternate soft and hard picking", "请交替轻重弹奏")
                },
            ),
            Some(Progress::Analyzing) => (
                r.text("Checking the last passage…", "正在用后段验证校准效果…")
                    .into(),
                r.text(
                    "Capture complete. The input is closed.",
                    "采集完成，输入已关闭。",
                ),
            ),
            None => (
                r.reference_blocker()
                    .unwrap_or(r.text("Capture one performance", "同步采集一次演奏"))
                    .into(),
                r.text(
                    "Set the DI in the top bar. Select the hardware's stereo return above.",
                    "在顶栏选择干声输入，在上方选择硬件效果声通道。",
                ),
            ),
        };
        panel(false, MINT)
            .items_center()
            .justify_center()
            .gap_3()
            .child(strong(title, 19., FG))
            .child(label(detail, 14., DIM))
            .child(mono(
                r.text(
                    "15 s    /    DI + stereo    /    Input only",
                    "15 秒    /    干声 + 立体声    /    仅采集输入",
                ),
                12.,
                BLUE,
            ))
    }

    fn match_graph(&self, m: &Report) -> Div {
        let r = &self.rig;
        let line = |values: [f32; 10]| values.map(|db| 1. + db / 60.).to_vec();
        let (curve, legend) = match m.validation.as_ref().filter(|v| v.rejected) {
            Some(v) => (v.trial.relative_bands_db, r.text("Trial", "未采用方案")),
            None => (m.after, r.text("Corrected", "校正后")),
        };
        let plot = ui::Curve::new("match-response", line(curve), vec![], 0, |_, _, _| {})
            .overlay(BLUE, line(m.before))
            .overlay(LILAC, line(m.target));
        let mut axis = col().h_full().justify_between();
        for val in ["0", "−15", "−30", "−45", "−60"] {
            axis = axis.child(mono(val, 11., DIM));
        }
        let mut hz = row().ml_8().justify_between();
        for val in [
            "31", "63", "125", "250", "500", "1k", "2k", "4k", "8k", "16k",
        ] {
            hz = hz.child(mono(val, 11., DIM));
        }
        col()
            .flex_1()
            .min_h_0()
            .gap_2()
            .child(
                row()
                    .gap_3()
                    .child(strong(r.text("Band energy", "各频段能量"), 14., FG))
                    .child(mono("dB   /   Hz", 11., DIM))
                    .child(div().flex_1())
                    .child(status_label(r.text("Original", "原音色"), BLUE))
                    .child(status_label(r.text("Target", "目标"), LILAC))
                    .child(status_label(legend, GOLD)),
            )
            .child(row().flex_1().min_h_0().gap_2().child(axis).child(plot))
            .child(hz)
    }

    fn match_results(&self, m: &Report, short: bool) -> Div {
        let r = &self.rig;
        // A rejected candidate deliberately equals the original. Preview the
        // attempted measurements here while Apply still uses the safe result.
        let trial = m
            .validation
            .as_ref()
            .filter(|v| v.rejected)
            .map(|v| &v.trial);
        let error = trial.map_or(m.error_after, |t| t.spectral_error_db);
        let mut detail = col()
            .w(px(if short { 204. } else { 236. }))
            .min_h_0()
            .rounded_xl()
            .bg(rgb(SURFACE))
            .p_4()
            .justify_between()
            .child(label(r.text("Spectral error", "频段误差"), 12., DIM))
            .child(strong(
                format!("{:.2}  →  {:.2} dB", m.error_before, error),
                if short { 17. } else { 20. },
                if trial.is_some() { GOLD } else { MINT },
            ));
        let timing = format!(
            "{:+.2} ms",
            m.offset as f32 * 1000. / r.session.format().rate as f32
        );
        let metrics = if let Some(v) = &m.validation {
            [
                (
                    r.text("Dynamics", "动态误差"),
                    format!(
                        "{:.2} → {:.2} dB",
                        v.envelope_before_db, v.trial.envelope_error_db
                    ),
                ),
                (
                    r.text("Level Δ", "响度差"),
                    format!(
                        "{:+.1} → {:+.1} LU",
                        v.loudness_before_lu, v.trial.loudness_delta_lu
                    ),
                ),
                (r.text("Offset", "偏移"), timing),
            ]
        } else {
            [
                (r.text("Offset", "偏移"), timing),
                (
                    r.text("Correlation", "相关系数"),
                    format!("{:+.3}", m.correlation),
                ),
                (r.text("Level trim", "电平调整"), format!("{:+} dB", m.trim)),
            ]
        };
        for (title, value) in metrics {
            detail = detail.child(
                row()
                    .justify_between()
                    .child(label(title, 12., DIM))
                    .child(mono(value, if short { 11. } else { 13. }, FG)),
            );
        }
        let mut gains = row().gap_2();
        let mut controls = vec![];
        if let Some(v) = &m.validation {
            let title = if v.input_locked {
                r.text("Locked", "输入锁定")
            } else {
                r.text("Input", "输入增益")
            };
            controls.push((
                title.to_owned(),
                v.trial.input_db - r.session.board().input_db,
            ));
        }
        controls.extend(
            m.centers
                .into_iter()
                .zip(trial.map_or(m.gains, |t| t.eq_db))
                .map(|(hz, gain)| (format!("{hz} Hz"), gain)),
        );
        if let Some(v) = &m.validation {
            controls.push((
                r.text("Output", "预设电平").to_owned(),
                v.trial.output_db - r.session.board().level_db,
            ));
        }
        for (name, gain) in controls {
            gains = gains.child(
                col()
                    .flex_1()
                    .rounded_lg()
                    .bg(rgb(SURFACE))
                    .px_3()
                    .py_2()
                    .child(mono(name, 11., DIM))
                    .child(strong(
                        format!("{gain:+} dB"),
                        15.,
                        if gain == 0 { FG } else { GOLD },
                    )),
            );
        }
        col()
            .flex_1()
            .min_h_0()
            .gap_3()
            .child(
                div()
                    .flex()
                    .flex_row()
                    .flex_1()
                    .min_h_0()
                    .gap_3()
                    .child(panel(false, MINT).child(self.match_graph(m)))
                    .child(detail),
            )
            .child(gains)
    }

    pub(super) fn match_page(
        &self,
        head: Div,
        short: bool,
        cx: &mut Context<Self>,
    ) -> (Div, Div, &'static str) {
        let r = &self.rig;
        let m = r.match_report();
        let listening = r.listening();
        if let (Some(l), Some(v)) = (
            listening.filter(|l| l.open),
            m.and_then(|m| m.validation.as_ref()),
        ) {
            return self.listening_page(head, l, v, short, cx);
        }
        let side_b = r.session.side_b();
        let can_apply = m.is_some_and(|v| &v.candidate != r.session.board());
        let usb = r.matching.mode == MatchMode::Usb;
        let available = (if usb {
            r.reference_blocker().is_none()
        } else {
            r.matching.dry.is_some() && r.matching.target.is_some()
        }) && !r.recording()
            && !r.loading();
        let head = head
            .when(!short || listening.is_none(), |h| {
                h.child(mono(format!("{} Hz", r.session.format().rate), 12., DIM))
            })
            .when(listening.is_some(), |h| {
                h.child(action_button(
                    "listen-match",
                    Icon::Wave.before(r.text("Listen", "对比试听")),
                    LILAC,
                    Action::Stage(Cue::Review(crate::rig::ListenCommand::Panel)),
                    !r.loading(),
                    cx,
                ))
            })
            .when(m.is_some(), |head| {
                head.child(ui::button(
                    "copy-match",
                    r.text("Copy report", "复制报告"),
                    BLUE,
                    !r.loading(),
                    cx.listener(|s, _, _, cx| {
                        if let Some(report) = s.rig.match_report() {
                            let data = report.measurements(s.rig.session.format().rate);
                            cx.write_to_clipboard(gpui::ClipboardItem::new_string(
                                data.to_string(),
                            ));
                            s.rig.message = s
                                .rig
                                .text(
                                    "Measurements copied without audio or file paths",
                                    "已复制测量数值，不含录音和文件路径",
                                )
                                .into();
                            s.show_feedback(false, cx);
                            cx.notify();
                        }
                    }),
                ))
            })
            .child(action_button(
                "fit-match",
                if usb {
                    r.text("Capture 15 s", "采集 15 秒")
                } else {
                    r.text("Analyze", "分析")
                },
                MINT,
                Action::Stage(Cue::AnalyzeMatch),
                available,
                cx,
            ))
            .child(action_button(
                "apply-match",
                if side_b {
                    r.text("Apply to B", "应用到 B")
                } else {
                    r.text("Apply to A", "应用到 A")
                },
                GOLD,
                Action::Stage(Cue::ApplyMatch),
                can_apply && !r.loading(),
                cx,
            ));
        let mut body = col()
            .flex_1()
            .min_h_0()
            .gap_3()
            .child(self.match_sources(cx))
            .child(if usb {
                self.usb_sources(short, cx)
            } else {
                row()
                    .gap_3()
                    .child(self.match_input(false, short, cx))
                    .child(self.match_input(true, short, cx))
            });
        let hint = if let Some(report) = m {
            body = body.child(self.match_results(report, short));
            if let Some(v) = report.validation.as_ref().filter(|v| v.rejected) {
                match &v.trial.strike {
                    Some(check) if check.too_dark() => r.text(
                        "The correction would dull the pick attack. STRIKE is unchanged.",
                        "校正会削弱拨弦的清晰度，已保留 STRIKE 原音色。",
                    ),
                    Some(check) if check.louder_returns() => r.text(
                        "The correction would make the echoes louder. STRIKE is unchanged.",
                        "校正会让回声相对变大，已保留 STRIKE 原音色。",
                    ),
                    _ if v.picking.as_ref().is_some_and(|p|p.regressed()) => r.text(
                        "The trial made soft and hard picks less like the reference. Original kept.",
                        "校正后轻重拨的动态与目标差距变大，已保留原音色。",
                    ),
                    _ if v.needs_pause => r.text(
                        "Couldn't check echoes. Near the end, play a note and mute the strings for half a second.",
                        "停顿不足，无法判断回声。请在演奏后段拨弦，轻触琴弦止音并停半秒。",
                    ),
                    _ => r.text(
                        "The correction did not hold up on the last passage. No changes made.",
                        "校正在后段未能稳定改善音色，已保留原预设。",
                    ),
                }
            } else if !can_apply {
                r.text(
                    "No useful correction found. The preset is unchanged.",
                    "未找到有效校正，预设保持不变。",
                )
            } else if report.validation.is_some() {
                r.text("Changes in dB. Apply to the current side, then compare with F7 or undo with ⌘Z.","数值为相对调整量。应用到当前侧后，按 F7 对比，按 ⌘Z 撤销。")
            } else if report.gains == [0; 4] {
                r.text(
                    "Level adjustment only. Apply, then load the DI and compare with F7.",
                    "仅调整预设电平。应用后载入 DI，按 F7 对比。",
                )
            } else {
                r.text(
                    "Adds an editable POST EQ. Load the DI after applying and press F7 to compare.",
                    "将新增可编辑的 POST 均衡器。应用后载入 DI，按 F7 对比。",
                )
            }
        } else if usb {
            body = body.child(self.capture_panel());
            if r.loading() {
                r.text(
                    "Esc cancels capture and discards the take.",
                    "按 Esc 取消并丢弃本次采集。",
                )
            } else {
                r.text("Use the same hardware preset. Vary your picking and pause briefly between notes near the end.","请选择对应硬件预设，前后两段都要轻重交替弹奏。后段请在音符间停半秒。")
            }
        } else {
            body = body.child(
                panel(false, MINT)
                    .items_center()
                    .justify_center()
                    .gap_3()
                    .child(
                        ui::name(
                            format!(
                                "{}   /   {}",
                                if side_b { "B" } else { "A" },
                                r.session.board().name
                            ),
                            15.,
                            GOLD,
                        )
                        .font_family(MONO_FONT),
                    )
                    .child(strong(
                        if r.loading() {
                            r.text("Analyzing…", "正在分析…")
                        } else {
                            r.text(
                                "Use the same performance for both files",
                                "两份录音请使用同一段演奏",
                            )
                        },
                        19.,
                        FG,
                    ))
                    .child(label(
                        r.text(
                            "Reamp the dry take through your reference rig to create the target.",
                            "将干声送入目标设备或软件效果链，录制处理后的声音作为目标。",
                        ),
                        14.,
                        DIM,
                    ))
                    .child(mono(
                        if r.matching.mode == MatchMode::Reference {
                            r.text(
                                "WAV    /    2–30 s    /    Play in both halves, with short pauses near the end",
                                "WAV    /    2–30 秒    /    前后两段都要有演奏，后段请在音符间留出停顿",
                            )
                        } else {
                            r.text(
                                "WAV    |    0.5–30 s    |    Mono / Stereo",
                                "WAV    |    0.5–30 秒    |    单声道 / 立体声",
                            )
                        },
                        12.,
                        BLUE,
                    )),
            );
            r.text(
                "Use the session sample rate. Analysis leaves both A/B presets unchanged.",
                "请使用当前会话的采样率。分析不会修改 A/B 两侧的预设。",
            )
        };
        (head, body, hint)
    }
}
