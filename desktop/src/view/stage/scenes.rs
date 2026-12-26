use super::*;

impl Studio {
    fn scene_card(&self, i: usize, short: bool, cx: &mut Context<Self>) -> Stateful<Div> {
        let r = &self.rig;
        let board = r.session.board();
        let scene = board.scenes[i];
        let selected = r.stage.scene == i;
        let current = board.scene_matches(i);
        let tint = [MINT, GOLD, LILAC][i];
        let name = [
            r.text("Clean", "清音"),
            r.text("Rhythm", "节奏"),
            r.text("Lead", "主音"),
        ][i];
        let mut card = panel(selected, tint)
            .justify_between()
            .child(
                row()
                    .h(px(20.))
                    .justify_between()
                    .child(
                        row()
                            .gap_2()
                            .child(mono(format!("{:02}", i + 1), 12., tint))
                            .when(scene.is_some(), |v| {
                                v.child(ui::keycap(format!("F{}", i + 10)))
                            })
                            .when(selected, |v| v.child(ui::keycap("←→"))),
                    )
                    .when(current, |v| {
                        v.child(status_label(r.text("Current", "当前"), tint))
                    }),
            )
            .child(strong(name, if short { 18. } else { 22. }, FG));
        if let Some(levels) = scene {
            let mut values =
                col()
                    .gap_2()
                    .bg(rgb(WELL))
                    .rounded_md()
                    .p(px(if short { 8. } else { 13. }));
            for (name, value) in [
                (
                    r.text("Input", "输入增益"),
                    format!("{:+} dB", levels.input_db),
                ),
                (
                    r.text("Output", "预设输出"),
                    format!("{:+} dB", levels.level_db),
                ),
                (
                    r.text("B mix", "B 路混合"),
                    if board.lanes[1].is_empty() {
                        "—".into()
                    } else {
                        format!("{}%", levels.blend)
                    },
                ),
            ] {
                values = values.child(
                    row()
                        .justify_between()
                        .child(label(name, 13., DIM))
                        .child(mono(value, 13., FG)),
                );
            }
            let mut pedals = row().h(px(8.)).gap_1();
            let mut count = 0;
            for pedal in board.pedals() {
                let enabled = pedal.scenes[i]
                    .as_ref()
                    .map_or(pedal.enabled, |p| p.enabled);
                count += usize::from(enabled);
                pedals = pedals.child(div().flex_1().h_full().rounded_sm().bg(rgb(if enabled {
                    art::family(pedal.kind).1
                } else {
                    EDGE
                })));
            }
            card = card.child(values).child(
                col()
                    .gap_2()
                    .child(
                        row()
                            .justify_between()
                            .child(label(r.text("Enabled", "已启用"), 12., DIM))
                            .child(mono(
                                format!("{count} / {} FX", board.pedals().count()),
                                12.,
                                tint,
                            )),
                    )
                    .child(pedals),
            );
        } else {
            card = card.child(
                col()
                    .items_center()
                    .justify_center()
                    .h(px(if short { 90. } else { 140. }))
                    .bg(rgb(RECESSED))
                    .rounded_lg()
                    .gap_2()
                    .child(ui::emblem(Icon::Plus, tint))
                    .child(
                        row()
                            .h(px(20.))
                            .gap_2()
                            .child(label(
                                r.text("Store current tone", "存入当前音色"),
                                13.,
                                DIM,
                            ))
                            .when(selected, |v| v.child(ui::keycap("W"))),
                    )
                    .id(("empty-store", i))
                    .when(!r.loading(), |v| {
                        v.cursor_pointer()
                            .hover(|s| s.bg(rgb(TILE)))
                            .on_click(cx.listener(move |s, _, w, cx| {
                                cx.stop_propagation();
                                s.store_scene(i, w, cx)
                            }))
                    }),
            );
        }
        let enabled = !r.loading();
        card.when(scene.is_some(), |card| {
            card.child(
                col()
                    .gap_2()
                    .child(
                        action_button(
                            ("recall-scene", i),
                            ui::shortcut(
                                if current {
                                    r.text("Current scene", "当前场景")
                                } else {
                                    r.text("Recall", "调用场景")
                                },
                                ["1", "2", "3"][i],
                            ),
                            tint,
                            Action::Stage(Cue::Recall(i)),
                            scene.is_some() && !current && enabled,
                            cx,
                        )
                        .w_full()
                        .when(selected && !current, |v| v.child(ui::keycap("↵")))
                        .when(current, |v| v.bg(rgb(RECESSED))),
                    )
                    .child(
                        row()
                            .gap_2()
                            .child(
                                ui::button(
                                    ("store-scene", i),
                                    if scene.is_some() {
                                        r.text("Replace…", "覆盖…")
                                    } else {
                                        r.text("Store", "存入")
                                    },
                                    FG,
                                    enabled,
                                    cx.listener(move |s, _, w, cx| s.store_scene(i, w, cx)),
                                )
                                .px_1()
                                .flex_1()
                                .when(selected, |v| v.child(ui::keycap("W"))),
                            )
                            .child(
                                ui::button(
                                    ("clear-scene", i),
                                    r.text("Clear…", "清空…"),
                                    RED,
                                    scene.is_some() && enabled,
                                    cx.listener(move |s, _, w, cx| {
                                        s.open_prompt(Form::ClearScene(i), w, cx)
                                    }),
                                )
                                .px_1()
                                .flex_1()
                                .when(selected, |v| v.child(ui::keycap("⌫"))),
                            ),
                    ),
            )
        })
        .when(scene.is_none(), |card| {
            card.child(mono(r.text("EMPTY", "空场景"), 11., SOFT))
        })
        .id(("scene", i))
        .cursor_pointer()
        .on_click(cx.listener(move |s, _, _, cx| {
            let cue = if scene.is_some() {
                Cue::Recall(i)
            } else {
                Cue::SelectScene(i)
            };
            s.apply(Action::Stage(cue), cx);
        }))
    }

    pub(super) fn scenes_page(
        &self,
        head: Div,
        short: bool,
        cx: &mut Context<Self>,
    ) -> (Div, Div, &'static str) {
        let r = &self.rig;
        let empty = r.session.board().scenes.iter().all(Option::is_none);
        let head = head
            .child(ui::shortcut_switch(
                "trails",
                label(r.text("Effect trails", "效果尾音"), 13., DIM),
                "P",
                r.session.trails(),
                MINT,
                cx.listener(|s, _, _, cx| s.apply(Action::Stage(Cue::Trails), cx)),
            ))
            .when(empty, |h| {
                h.child(action_button(
                    "seed",
                    ui::shortcut(r.text("Create 3 scenes", "创建三场景"), "D"),
                    GOLD,
                    Action::Stage(Cue::Seed),
                    !r.loading(),
                    cx,
                ))
            });
        let body = div().flex().flex_row().flex_1().min_h_0().gap_3().children(
            (0..SCENES)
                .map(|i| self.scene_card(i, short, cx))
                .collect::<Vec<_>>(),
        );
        let hint = if r.session.alternate().is_some() {
            r.text("A/B comparison keeps tails separate. End the comparison to let delay and reverb ring across changes.","A/B 对比期间不保留切换尾音。结束对比后可延续延迟和混响。")
        } else if empty {
            r.text("Create all three from the current tone or store a single scene. Save the preset to keep your scenes.","可从当前音色创建三场景，也可单独存入。保存预设即可保留场景。")
        } else {
            r.text(
                "Select a scene with the arrow keys or Tab. Save the preset to keep your changes.",
                "用方向键或 Tab 选择场景。保存预设即可保留场景修改。",
            )
        };
        (head, body, hint)
    }
}
