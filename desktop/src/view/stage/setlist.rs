use super::*;

impl Studio {
    fn song_row(&self, index: usize, short: bool, cx: &mut Context<Self>) -> Div {
        let r = &self.rig;
        let Some(board) = r.shelf.setlist().get(index) else {
            return div();
        };
        let selected = index == r.stage.song;
        let current = r.session.board() == board;
        div().h(px(if short { 54. } else { 62. })).pb_1().child(
            row()
                .id(("song-row", index))
                .size_full()
                .px_3()
                .gap_3()
                .rounded_md()
                .bg(rgb(if selected { SELECTED } else { RECESSED }))
                .hover(|v| v.bg(rgb(EDGE)))
                .cursor_pointer()
                .child(mono(
                    format!("{:02}", index + 1),
                    14.,
                    if selected { GOLD } else { SOFT },
                ))
                .child(
                    ui::name_block(board.name.clone(), 14., if selected { GOLD } else { FG })
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .flex_1()
                        .min_w_0(),
                )
                .child(
                    col()
                        .items_end()
                        .flex_shrink_0()
                        .when(current, |v| {
                            v.child(status_label(r.text("Current", "当前"), MINT))
                        })
                        .child(mono(format!("{:02} FX", board.pedals().count()), 11., DIM)),
                )
                .child(action_button(
                    ("load-song", index),
                    if selected {
                        ui::shortcut(r.text("Load", "载入"), "↵")
                    } else {
                        r.text("Load", "载入").into()
                    },
                    BLUE,
                    Action::Stage(Cue::LoadSong(index)),
                    !r.loading(),
                    cx,
                ))
                .when(self.show_hints(), |v| {
                    v.tooltip(ui::tooltip(board.name.clone()))
                })
                .on_click(cx.listener(move |s, _, _, cx| {
                    s.apply(Action::Stage(Cue::SelectSong(index)), cx)
                })),
        )
    }

    pub(super) fn setlist_page(
        &self,
        head: Div,
        short: bool,
        cx: &mut Context<Self>,
    ) -> (Div, Div, &'static str) {
        let r = &self.rig;
        let list = r.shelf.setlist();
        let n = list.len();
        let i = r.stage.song;
        let idle = !r.loading();
        let head = head
            .child(mono(format!("{n:02} / {MAX_SONGS}"), 12., SOFT))
            .child(
                action_button(
                    "add-song",
                    Icon::Plus.shortcut(r.text("Add current", "添加当前音色"), "W"),
                    GOLD,
                    Action::Stage(Cue::Append),
                    idle && n < MAX_SONGS,
                    cx,
                )
                .bg(rgb(WARM)),
            );
        let Some(board) = list.get(i) else {
            return (
                head,
                col()
                    .flex_1()
                    .items_center()
                    .justify_center()
                    .rounded_xl()
                    .bg(rgb(SURFACE))
                    .gap_4()
                    .child(ui::emblem(Icon::Library, GOLD))
                    .child(strong(r.text("Build a setlist", "创建演出曲目单"), 20., FG))
                    .child(label(
                        r.text(
                            "Choose a preset in the library and add it here, including any edits.",
                            "从左侧选择预设，将音色和当前编辑一起加入曲目单。",
                        ),
                        14.,
                        DIM,
                    ))
                    .child(button(
                        "first-song",
                        ui::shortcut(r.text("Add current tone", "添加当前音色"), "W"),
                        GOLD,
                        Action::Stage(Cue::Append),
                        cx,
                    )),
                r.text(
                    "Each entry stores a snapshot of the complete tone and its scenes.",
                    "每个曲目都会保存整套音色和场景的快照。",
                ),
            );
        };
        let total = board.scenes.iter().flatten().count();
        let order = panel(false, EDGE)
            .gap_3()
            .child(
                row()
                    .justify_between()
                    .child(
                        row()
                            .gap_2()
                            .child(strong(r.text("Running order", "演出顺序"), 14., FG))
                            .child(ui::keycap("↑↓")),
                    )
                    .child(mono(format!("{:02} / {n:02}", i + 1), 12., DIM)),
            )
            .child(
                col().flex_1().min_h_0().child(
                    gpui::uniform_list(
                        "songs",
                        n,
                        cx.processor(move |s, range: std::ops::Range<usize>, _, cx| {
                            range.map(|k| s.song_row(k, short, cx)).collect()
                        }),
                    )
                    .track_scroll(self.songs.clone())
                    .size_full(),
                ),
            )
            .child(
                row()
                    .gap_2()
                    .child(
                        action_button(
                            "song-prev",
                            ui::shortcut(r.text("Previous", "上一首"), "PgUp"),
                            FG,
                            Action::Stage(Cue::StepSong(Song::Previous)),
                            idle,
                            cx,
                        )
                        .flex_1(),
                    )
                    .child(
                        action_button(
                            "song-next",
                            ui::shortcut(r.text("Next", "下一首"), "PgDn"),
                            GOLD,
                            Action::Stage(Cue::StepSong(Song::Next)),
                            idle,
                            cx,
                        )
                        .flex_1(),
                    ),
            );
        let detail = panel(false, EDGE)
            .justify_between()
            .child(
                row()
                    .gap_3()
                    .child(mono(format!("{:02}", i + 1), 22., GOLD))
                    .child(
                        ui::name_block(board.name.clone(), 17., FG)
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .id("selected-song")
                            .when(self.show_hints(), |v| {
                                v.tooltip(ui::tooltip(board.name.clone()))
                            }),
                    ),
            )
            .child(path_rows(board, true, None))
            .child(
                col()
                    .gap_2()
                    .child(
                        row()
                            .justify_between()
                            .child(label(r.text("Scenes", "场景"), 13., DIM))
                            .child(mono(format!("{total} / {SCENES}"), 13., LILAC)),
                    )
                    .child(
                        row()
                            .justify_between()
                            .child(label(r.text("Preset output", "预设输出"), 13., DIM))
                            .child(mono(format!("{:+} dB", board.level_db), 13., FG)),
                    ),
            )
            .child(
                col()
                    .gap_2()
                    .child(
                        action_button(
                            "load-current",
                            ui::shortcut(r.text("Load selected", "载入所选曲目"), "↵"),
                            GOLD,
                            Action::Stage(Cue::LoadSong(i)),
                            idle,
                            cx,
                        )
                        .w_full()
                        .bg(rgb(WARM)),
                    )
                    .child(
                        row()
                            .gap_2()
                            .children(
                                [
                                    (
                                        "earlier-song",
                                        true,
                                        r.text("Earlier", "前移"),
                                        i.saturating_sub(1),
                                        idle && i > 0,
                                    ),
                                    (
                                        "later-song",
                                        false,
                                        r.text("Later", "后移"),
                                        i + 1,
                                        idle && i + 1 < n,
                                    ),
                                ]
                                .map(
                                    |(id, up, title, to, enabled)| {
                                        action_button(
                                            id,
                                            ui::shortcut(title, if up { "←" } else { "→" }),
                                            FG,
                                            Action::Stage(Cue::MoveSong(to)),
                                            enabled,
                                            cx,
                                        )
                                        .px_1()
                                        .flex_1()
                                    },
                                ),
                            )
                            .child(
                                ui::button(
                                    "remove-song",
                                    ui::shortcut(r.text("Remove…", "移除…"), "⌫"),
                                    RED,
                                    idle,
                                    cx.listener(move |s, _, w, cx| {
                                        s.open_prompt(Form::RemoveSong(i), w, cx)
                                    }),
                                )
                                .flex_1()
                                .px_1(),
                            ),
                    ),
            );
        let body = div()
            .flex()
            .flex_row()
            .flex_1()
            .min_h_0()
            .gap_3()
            .child(order)
            .child(col().w(gpui::relative(0.42)).child(detail));
        (
            head,
            body,
            r.text(
                "Select a song to change its position. Load it to switch tones.",
                "选中曲目后可调整顺序，载入曲目才会切换音色。",
            ),
        )
    }
}
