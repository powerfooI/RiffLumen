//! Compare complete tones on the same dry signal. LUFS values come from the
//! session's offline analysis, never from the instantaneous output meter.
use super::*;

impl Studio {
    fn side_card(&self, b: bool, short: bool, cx: &mut Context<Self>) -> Stateful<Div> {
        let r = &self.rig;
        let s = &r.session;
        let active = s.side_b() == b;
        let tint = if b { BLUE } else { GOLD };
        let alternate = s.alternate().unwrap_or(s.board());
        let (board, other) = if active {
            (s.board(), alternate)
        } else {
            (alternate, s.board())
        };
        let cmp = s.comparison();
        let level = cmp.level(board);
        let waiting = cmp.pending() || r.stage.measure_at.is_some();
        let value = level.map_or_else(
            || if waiting { "…" } else { "—" }.into(),
            |v| format!("{v:.1}"),
        );
        let trim = cmp.correction(board, Some(other));
        let correction = if !cmp.enabled || s.bypassed() {
            r.text("Off", "关闭").into()
        } else if active && trim.is_none() && cmp.trim != 0. {
            format!("{:+.1} dB", cmp.trim)
        } else {
            trim.map_or_else(|| "—".into(), |v| format!("{v:+.1} dB"))
        };
        let mut card = panel(active, tint)
            .justify_between()
            .child(
                row()
                    .gap_3()
                    .child(
                        row()
                            .w(px(40.))
                            .h(px(40.))
                            .rounded_lg()
                            .justify_center()
                            .bg(rgb(if active { tint } else { TILE }))
                            .child(strong(
                                if b { "B" } else { "A" },
                                22.,
                                if active { BG } else { tint },
                            )),
                    )
                    .child(
                        col()
                            .flex_1()
                            .min_w_0()
                            .child(
                                ui::name_block(board.name.clone(), 16., FG)
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .id(("compare-name", b as usize))
                                    .when(self.show_hints(), |v| {
                                        v.tooltip(ui::tooltip(board.name.clone()))
                                    }),
                            )
                            .child(mono(
                                format!(
                                    "{:02} FX   |   {:+} dB",
                                    board.pedals().count(),
                                    board.level_db
                                ),
                                11.,
                                DIM,
                            )),
                    )
                    .child(if active {
                        status_label(r.text("Selected", "已选择"), tint)
                    } else {
                        label(r.text("Select", "选择"), 12., tint)
                    }),
            )
            .child(path_rows(board, short, Some(other)))
            .child(
                col()
                    .gap_2()
                    .child(
                        row()
                            .justify_between()
                            .child(label(r.text("Estimated loudness", "预估响度"), 13., DIM))
                            .child(
                                row()
                                    .gap_2()
                                    .child(strong(value, if short { 18. } else { 22. }, tint))
                                    .child(mono("LUFS", 11., DIM)),
                            ),
                    )
                    .child(
                        div()
                            .rounded_sm()
                            .overflow_hidden()
                            .w_full()
                            .h(px(5.))
                            .bg(rgb(EDGE))
                            .child(div().rounded_sm().bg(rgb(tint)).h_full().w(gpui::relative(
                                level.map_or(0., |db| ((db + 60.) / 60.).clamp(0., 1.)),
                            ))),
                    )
                    .child(
                        row()
                            .justify_between()
                            .child(label(r.text("Monitor trim", "监听补偿"), 13., DIM))
                            .child(mono(correction, 13., FG)),
                    ),
            );
        if !active && !r.loading() {
            card = card.cursor_pointer().hover(|v| v.bg(rgb(TILE)));
        }
        div()
            .id(("tone-side", usize::from(b)))
            .flex()
            .flex_1()
            .min_w_0()
            .child(card)
            .when(!active && !r.loading(), |v| {
                v.on_click(cx.listener(|s, _, _, cx| s.apply(Action::Stage(Cue::Swap), cx)))
            })
    }

    pub(super) fn compare_page(
        &self,
        head: Div,
        short: bool,
        cx: &mut Context<Self>,
    ) -> (Div, Div, &'static str) {
        let r = &self.rig;
        let session = &r.session;
        let t = session.transport();
        let cmp = session.comparison();
        let head = head
            .child(button(
                "tone-match",
                r.text("Tone Match", "音色匹配"),
                MINT,
                Action::Stage(Cue::ToneMatch),
                cx,
            ))
            .child(ui::shortcut_switch(
                "match-loudness",
                label(
                    r.text("Level match", "响度匹配"),
                    13.,
                    if cmp.enabled { MINT } else { DIM },
                ),
                "N",
                cmp.enabled,
                MINT,
                cx.listener(|s, _, _, cx| s.apply(Action::Stage(Cue::Match), cx)),
            ))
            .child(button(
                "swap",
                ui::shortcut(r.text("Switch", "切换"), "F7"),
                FG,
                Action::Stage(Cue::Swap),
                cx,
            ))
            .child(self.end_compare_button(cx));
        let dry = t.reamp();
        let source = if t.decoding() {
            r.text("Loading…", "加载中…").into()
        } else if dry {
            t.path()
                .and_then(|p| p.file_name())
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned()
        } else {
            r.text("Reference plucks (2 s)", "参考拨弦（2 秒）")
                .to_owned()
        };
        let can_play = dry && session.is_monitoring() && !t.decoding();
        let mut transport = row()
            .gap_2()
            .px_4()
            .h(px(if short { 68. } else { 84. }))
            .rounded_lg()
            .bg(rgb(SURFACE))
            .child(
                col()
                    .flex_1()
                    .min_w_0()
                    .child(label(r.text("Analysis source", "分析信号"), 12., DIM))
                    .child(ui::name(source, 14., FG).font_weight(gpui::FontWeight::SEMIBOLD)),
            )
            .child(button(
                "compare-takes",
                r.text("Dry takes", "干声录音"),
                BLUE,
                Action::Category(rifflumen::library::Category::Recording),
                cx,
            ))
            .child(action_button(
                "compare-last",
                ui::shortcut(r.text("Last take", "最近干声"), "Y"),
                FG,
                Action::PracticeCommand(Jam::Reamp),
                t.last_take().is_some() && !t.decoding() && !r.recording(),
                cx,
            ));
        if r.matching
            .replay
            .as_deref()
            .is_some_and(|path| !dry || t.path() != Some(path))
        {
            transport = transport.child(action_button(
                "match-di",
                r.text("Load DI", "载入 DI"),
                MINT,
                Action::Stage(Cue::ReplayMatch),
                !t.decoding() && !r.recording() && !r.loading(),
                cx,
            ));
        }
        if dry {
            transport = transport
                .child(action_button(
                    "compare-play",
                    if r.playing() {
                        Icon::Pause.before(r.text("Pause", "暂停"))
                    } else {
                        Icon::Play.before(r.text("Play", "播放"))
                    },
                    MINT,
                    Action::PracticeCommand(Jam::Play(Playback::Toggle)),
                    can_play,
                    cx,
                ))
                .child(
                    button(
                        "compare-repeat",
                        Icon::Repeat.before(r.text("Loop", "循环")),
                        if t.mix().repeat { GOLD } else { FG },
                        Action::PracticeCommand(Jam::Repeat),
                        cx,
                    )
                    .when(t.mix().repeat, |v| v.bg(rgb(WARM))),
                );
        }
        let hint = if session.bypassed() {
            r.text(
                "Bypass is on. Press B to hear the effects and monitor trim.",
                "旁通已开启。按 B 恢复效果和监听补偿。",
            )
        } else if dry && !session.is_monitoring() {
            r.text("Press Space to monitor, then Return to play the dry take. Analysis uses the first 6 seconds at most.","按空格开启监听，回车重放干声。分析使用录音开头最多 6 秒。")
        } else if !cmp.pending()
            && r.stage.measure_at.is_none()
            && (cmp.level(session.board()).is_none()
                || session.alternate().is_some_and(|b| cmp.level(b).is_none()))
        {
            r.text(
                "No measurement. Check the files or choose a longer dry take with audible signal.",
                "无法测量。请检查文件，或选择较长且有信号的干声。",
            )
        } else if session
            .alternate()
            .is_some_and(|other| other.lanes != session.board().lanes)
        {
            r.text(
                "White lines mark changed slots. F7 switches sides. N matches monitor levels.",
                "白色下划线标出有变化的槽位。F7 切换音色，N 匹配监听响度。",
            )
        } else {
            r.text("Load a preset into the selected side. Hide keeps both tones. End A/B keeps the selected one.","选中 A 或 B，再从左侧载入预设。收起会保留两套音色，结束对比只保留选中的一套。")
        };
        let body = col()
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
                    .child(self.side_card(false, short, cx))
                    .child(self.side_card(true, short, cx)),
            )
            .child(transport);
        (head, body, hint)
    }
}
