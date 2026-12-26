use super::*;
use crate::rig::{ListenCommand as Cmd, Listening};
use rifflumen::tone_match::Validation;

fn command(cmd: Cmd) -> Action {
    Action::Stage(Cue::Review(cmd))
}

// All rows share the same scale. Keep the actual values visible even
// when the bars saturate at the limits.
fn deltas(values: Option<[f32; 2]>, count: usize) -> Div {
    let mut plot = div().relative().flex_1().h(px(22.));
    for (i, tint) in [BLUE, GOLD].into_iter().take(count).enumerate() {
        let value = values.map_or(0., |v| v[i]).clamp(-6., 6.) / 12.;
        let bar = div()
            .absolute()
            .h(px(5.))
            .rounded_full()
            .bg(rgb(tint))
            .left(gpui::relative(0.5 + value.min(0.)))
            .w(gpui::relative(value.abs()));
        plot = plot.child(
            div()
                .absolute()
                .top(px(4. + i as f32 * 9.))
                .w_full()
                .rounded_full()
                .bg(rgb(LINE))
                .h(px(5.))
                .child(bar),
        );
    }
    plot.child(
        div()
            .absolute()
            .h_full()
            .left(gpui::relative(0.5))
            .w(px(1.))
            .bg(rgb(DIM)),
    )
}

impl Studio {
    pub(super) fn listening_page(
        &self,
        head: Div,
        l: &Listening,
        v: &Validation,
        short: bool,
        cx: &mut Context<Self>,
    ) -> (Div, Div, &'static str) {
        let r = &self.rig;
        let n = l.audio.count();
        let names = [
            r.text("Reference", "目标录音"),
            r.text("Original", "原音色"),
            if v.rejected {
                r.text("Trial", "未采用方案")
            } else {
                r.text("Corrected", "校正后")
            },
        ];
        let head = head
            .child(mono(format!("{:.1} LUFS", l.audio.lufs()), 12., MINT))
            .child(button(
                "review-blind",
                if l.blind {
                    r.text("Reveal", "揭晓")
                } else {
                    r.text("Blind test", "盲听")
                },
                LILAC,
                command(if l.blind { Cmd::Reveal } else { Cmd::Blind }),
                cx,
            ));
        let mut picks = row().gap_3();
        for i in 0..n {
            let active = l.selected == i;
            let source = l.order[i];
            let tint = if l.blind {
                MINT
            } else {
                [LILAC, BLUE, GOLD][source]
            };
            let name = if l.blind {
                r.text("Sample", "试听")
            } else {
                names[source]
            };
            picks = picks.child(
                button(
                    ("review-pick", i),
                    format!("0{}    {name}", i + 1),
                    if active { tint } else { FG },
                    command(Cmd::Select(i)),
                    cx,
                )
                .flex_1()
                .h(px(if short { 48. } else { 60. }))
                .rounded_lg()
                .border_1()
                .border_color(rgb(if active { tint } else { LINE }))
                .bg(rgb(if active { RAISED } else { SURFACE })),
            );
        }
        let playing = l.playing();
        let len = l
            .audio
            .region(l.region)
            .map_or(l.audio.frames(), |s| s.len());
        let duration = len as f32 / l.audio.rate() as f32;
        let position = l.position().min(len) as f32 / l.audio.rate() as f32;
        let transport = row()
            .gap_3()
            .child(button(
                "review-play",
                if playing {
                    Icon::Stop.before(r.text("Stop", "停止"))
                } else {
                    Icon::Play.before(r.text("Play loop", "循环播放"))
                },
                MINT,
                command(Cmd::Toggle),
                cx,
            ))
            .when(l.audio.region(1).is_some(), |bar| {
                let mut tabs = row().gap_1().rounded_lg().p_1().bg(rgb(WELL));
                for (i, title) in [
                    r.text("Full", "整段"),
                    r.text("Soft", "轻拨"),
                    r.text("Hard", "重拨"),
                ]
                .into_iter()
                .enumerate()
                {
                    let active = i == l.region;
                    tabs = tabs.child(
                        button(
                            ("listen-region", i),
                            title,
                            if active { MINT } else { DIM },
                            command(Cmd::Region(i)),
                            cx,
                        )
                        .h(px(26.))
                        .px_2()
                        .bg(rgb(if active { EDGE } else { WELL })),
                    );
                }
                bar.child(tabs)
            })
            .child(mono(format!("{position:04.1} s"), 12., FG))
            .child(
                div().flex_1().rounded_full().h(px(5.)).bg(rgb(LINE)).child(
                    div()
                        .h_full()
                        .bg(rgb(MINT))
                        .rounded_full()
                        .w(gpui::relative(position / duration)),
                ),
            )
            .child(mono(format!("{duration:04.1} s"), 12., DIM));
        let mut body = col()
            .flex_1()
            .min_h_0()
            .gap_3()
            .child(picks)
            .child(transport);
        if l.blind {
            body = body.child(
                panel(false, MINT)
                    .items_center()
                    .justify_center()
                    .gap_3()
                    .child(Icon::Wave.draw(MINT))
                    .child(strong(
                        r.text("Which sound do you prefer?", "你更喜欢哪一个声音？"),
                        19.,
                        FG,
                    ))
                    .child(label(
                        r.text(
                            "Switch freely, select your favorite, then reveal the order.",
                            "随时切换试听，选中喜欢的声音后点击「揭晓」。",
                        ),
                        13.,
                        DIM,
                    )),
            );
        } else {
            let mut table = panel(false, MINT).justify_between();
            let row_data = |label_text: &'static str,
                            sub: &'static str,
                            values: Option<[f32; 2]>,
                            signed: bool| {
                let mut line = row()
                    .gap_2()
                    .child(strong(label_text, 13., FG).w(px(115.)))
                    .child(label(sub, 12., DIM).w(px(145.)))
                    .child(deltas(values, n - 1));
                for i in 0..n - 1 {
                    let value = values
                        .map(|pair| {
                            if signed {
                                format!("{:+.1} dB", pair[i])
                            } else {
                                format!("{:.1} dB", pair[i])
                            }
                        })
                        .unwrap_or_else(|| "—".into());
                    line = line.child(mono(value, 13., [BLUE, GOLD][i]).w(px(118.)).text_right());
                }
                line
            };
            let mut titles = row()
                .gap_2()
                .child(
                    strong(
                        r.text("Difference from reference", "与目标录音的差异"),
                        14.,
                        FG,
                    )
                    .w(px(268.)),
                )
                .child(
                    row()
                        .flex_1()
                        .justify_between()
                        .child(mono("−6", 11., DIM))
                        .child(mono("0 dB", 11., DIM))
                        .child(mono("+6", 11., DIM)),
                );
            for (i, tint) in [BLUE, GOLD].iter().enumerate().take(n - 1) {
                titles = titles.child(strong(names[i + 1], 12., *tint).w(px(118.)).text_right());
            }
            table = table
                .child(titles)
                .child(div().h(px(1.)).bg(rgb(LINE)))
                .child(row_data(
                    r.text("Body", "低频厚度"),
                    "125 / 250 Hz",
                    Some(v.body_delta_db),
                    true,
                ))
                .child(row_data(
                    r.text("Presence", "高频清晰度"),
                    "2 / 4 kHz",
                    Some(v.presence_delta_db),
                    true,
                ))
                .child(row_data(
                    r.text("Dynamics", "动态"),
                    r.text("Envelope error", "包络误差"),
                    Some([v.envelope_before_db, v.trial.envelope_error_db]),
                    false,
                ))
                .child(row_data(
                    r.text("Pick contrast", "拨弦强弱差"),
                    if v.picking.is_some() {
                        r.text("Hard minus soft", "重拨减轻拨")
                    } else {
                        r.text("Need varied picks", "缺少不同力度的拨弦")
                    },
                    v.picking.as_ref().map(|p| p.attack_delta_db),
                    true,
                ))
                .child(row_data(
                    r.text("Echoes", "回声"),
                    if v.return_delta_db.is_some() {
                        r.text("Tail relative to notes", "尾音相对拨弦")
                    } else {
                        r.text("No sustained pause", "停顿不足，无法测量")
                    },
                    v.return_delta_db,
                    true,
                ));
            body = body.child(table);
        }
        let hint = if r.session.has_audio_output() {
            r.text(
                "Stop monitoring and playback before listening.",
                "请先关闭监听并停止回放，再开始试听。",
            )
        } else if r.session.muted() {
            r.text(
                "Output is muted. Unmute to listen.",
                "输出已静音，请取消静音后试听。",
            )
        } else if l.blind {
            r.text(
                "Random order. All clips share the same level and playhead.",
                "顺序已打乱，所有片段共用相同响度和播放位置。",
            )
        } else {
            r.text("Level matched. Boost above 0 dB is disabled during listening. Back returns to the report.","已匹配响度。试听时总音量上限为 0 dB。点击返回查看校准报告。")
        };
        (head, body, hint)
    }
}
