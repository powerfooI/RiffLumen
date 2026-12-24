//! Analyze two recordings off the audio thread and review a reversible edit.
use super::*;
use gpui::PathPromptOptions;
use rifflumen::tone_match::{Report, CENTERS};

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

    fn match_graph(&self, m: &Report) -> Div {
        let r = &self.rig;
        let line = |values: [f32; 10]| values.map(|db| 1. + db / 60.).to_vec();
        let plot = ui::Curve::new("match-response", line(m.after), vec![], 0, |_, _, _| {})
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
                    .child(status_label(r.text("Corrected", "校正后"), GOLD)),
            )
            .child(row().flex_1().min_h_0().gap_2().child(axis).child(plot))
            .child(hz)
    }

    fn match_results(&self, m: &Report, short: bool) -> Div {
        let r = &self.rig;
        let mut detail = col()
            .w(px(if short { 204. } else { 236. }))
            .min_h_0()
            .rounded_xl()
            .bg(rgb(SURFACE))
            .p_4()
            .justify_between()
            .child(label(r.text("Weighted error", "加权误差"), 12., DIM))
            .child(strong(
                format!("{:.2}  →  {:.2} dB", m.error_before, m.error_after),
                if short { 17. } else { 20. },
                MINT,
            ));
        for (title, value) in [
            (
                r.text("Offset", "偏移"),
                format!(
                    "{:+.2} ms",
                    m.offset as f32 * 1000. / r.session.format().rate as f32
                ),
            ),
            (
                r.text("Correlation", "相关系数"),
                format!("{:+.3}", m.correlation),
            ),
            (r.text("Level trim", "电平调整"), format!("{:+} dB", m.trim)),
        ] {
            detail = detail.child(
                row()
                    .justify_between()
                    .child(label(title, 12., DIM))
                    .child(mono(value, 13., FG)),
            );
        }
        let mut gains = row().gap_2();
        for (freq, gain) in CENTERS.into_iter().zip(m.gains) {
            gains = gains.child(
                col()
                    .flex_1()
                    .rounded_lg()
                    .bg(rgb(SURFACE))
                    .px_3()
                    .py_2()
                    .child(mono(format!("{freq} Hz"), 11., DIM))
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
        let side_b = r.session.side_b();
        let can_apply = m.is_some_and(|v| &v.candidate != r.session.board());
        let available = r.matching.dry.is_some()
            && r.matching.target.is_some()
            && !r.recording()
            && !r.loading();
        let head = head
            .child(mono(format!("{} Hz", r.session.format().rate), 12., DIM))
            .child(action_button(
                "fit-match",
                r.text("Analyze", "分析"),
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
        let mut body = col().flex_1().min_h_0().gap_3().child(
            row()
                .gap_3()
                .child(self.match_input(false, short, cx))
                .child(self.match_input(true, short, cx)),
        );
        let hint = if let Some(report) = m {
            body = body.child(self.match_results(report, short));
            if !can_apply {
                r.text(
                    "No useful correction found. The preset is unchanged.",
                    "未找到有效校正，预设保持不变。",
                )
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
                        r.text(
                            "WAV    |    0.5–30 s    |    Mono / Stereo",
                            "WAV    |    0.5–30 秒    |    单声道 / 立体声",
                        ),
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
