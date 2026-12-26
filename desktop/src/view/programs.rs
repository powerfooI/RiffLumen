use super::*;
use crate::rig::ProgramSlot;
use overlays::Form;

impl Studio {
    pub(super) fn slot_page(&self, short: bool, cx: &mut Context<Self>) -> Div {
        let r = &self.rig;
        let mut list = col().flex_1().min_h_0().gap_3();
        for (i, state) in r.slots.iter().enumerate() {
            let n = i + 1;
            let (name, detail, occupied, locked) = match state {
                ProgramSlot::Empty => (r.text("Empty", "空槽位"), String::new(), false, false),
                ProgramSlot::Unavailable => (
                    r.text("Unavailable", "无法读取"),
                    r.text(
                        "Check the preset and its files.",
                        "请检查预设及其引用文件。",
                    )
                    .to_owned(),
                    false,
                    true,
                ),
                ProgramSlot::Occupied(board) => (
                    board.name.as_str(),
                    format!(
                        "{} FX   |   {:+} dB",
                        board.pedals().count(),
                        board.level_db
                    ),
                    true,
                    false,
                ),
            };
            list = list.child(
                row()
                    .flex_1()
                    .rounded_lg()
                    .px_5()
                    .bg(rgb(SURFACE))
                    .border_1()
                    .border_color(rgb(EDGE))
                    .gap_4()
                    .child(mono(
                        format!("U{n:02}"),
                        18.,
                        if occupied { GOLD } else { SOFT },
                    ))
                    .child(
                        col()
                            .min_w_0()
                            .flex_1()
                            .child(
                                ui::name(
                                    if r.loading() { "…" } else { name }.to_owned(),
                                    16.,
                                    if locked { RED } else { FG },
                                )
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .id(("slot-name", i))
                                .tooltip(ui::tooltip(name.to_owned())),
                            )
                            .when(!detail.is_empty(), |v| {
                                v.child(label(detail, 12., DIM).truncate())
                            }),
                    )
                    .when(occupied, |v| {
                        v.child(action_button(
                            ("recall", i),
                            r.text("Load", "载入"),
                            BLUE,
                            Action::ReadSlot(n),
                            !r.loading(),
                            cx,
                        ))
                    })
                    .child(
                        ui::button(
                            ("store", i),
                            if occupied {
                                r.text("Replace…", "覆盖…")
                            } else {
                                r.text("Write here", "写入此处")
                            },
                            GOLD,
                            !locked && !r.loading(),
                            cx.listener(move |s, _, w, cx| {
                                if occupied {
                                    s.open_prompt(Form::Slot(n), w, cx)
                                } else {
                                    s.apply(Action::WriteSlot(n), cx)
                                }
                            }),
                        )
                        .w(px(106.)),
                    ),
            );
        }
        col()
            .mx_5()
            .mb_4()
            .flex_1()
            .min_h_0()
            .gap_3()
            .child(
                row()
                    .justify_between()
                    .child(ui::heading(
                        Icon::Library,
                        r.text("Plugin user slots", "插件用户槽位"),
                        GOLD,
                    ))
                    .child(
                        row()
                            .gap_2()
                            .child(self.toolbar_button(
                                "refresh-slots",
                                Icon::Refresh,
                                Action::Slots,
                                r.text("Refresh slots", "刷新槽位"),
                                Some("⌘P"),
                                cx,
                            ))
                            .child(toolbar_divider())
                            .child(self.close_button("close-slots", cx)),
                    ),
            )
            .child({
                let size = if short { 12. } else { 13. };
                if let Some(message) = self.slot_notice() {
                    row().gap_2().child(Icon::Check.draw(MINT))
                        .child(label(message.to_owned(), size, MINT).truncate())
                } else {
                    label(
                        r.text(
                            "Write the current tone to a plugin slot. Your saved preset stays unchanged.",
                            "将当前音色写入插件槽位。原预设的保存状态保持不变。",
                        ),
                        size,
                        DIM,
                    )
                }
            })
            .child(list)
    }
}
