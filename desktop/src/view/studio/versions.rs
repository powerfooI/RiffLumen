use super::*;
use overlays::Form;

impl Studio {
    pub(super) fn versions_view(&self, cx: &mut Context<Self>) -> Div {
        let r = &self.rig;
        let h = &r.hub;
        let Some(path) = h.selected.as_ref() else {
            return col();
        };
        let take = h.selected_take();
        let tone = take.and_then(|t| t.tone.as_deref());
        let star = take.is_some_and(|t| t.star);
        let editable = r.studio_writable() && !r.loading() && !r.recording();
        let versions = h.versions();
        let mut list = col().gap_2().flex_shrink_0();
        let mut active = 0;
        for (i, id) in versions.iter().enumerate() {
            let file = path.with_file_name(id);
            let selected = file == *path;
            if selected {
                active = i;
            }
            let meta = h.take(&file);
            let title = h.title(&file);
            let note = meta.map(|t| t.note.as_str()).filter(|n| !n.is_empty());
            let detail = note
                .or_else(|| meta?.tone.as_ref().map(|t| t.board.name.as_str()))
                .unwrap_or(r.text("Audio only", "仅音频"));
            let tint = if selected { GOLD } else { DIM };
            list = list.child(
                row()
                    .gap_3()
                    .rounded_lg()
                    .border_1()
                    .border_color(rgb(if selected { GOLD } else { LINE }))
                    .bg(rgb(if selected { RAISED } else { SURFACE }))
                    .p_3()
                    .child(mono(format!("{:02}", i + 1), 16., tint))
                    .child(
                        col()
                            .gap_1()
                            .flex_1()
                            .min_w_0()
                            .child(ui::name(title, 15., FG))
                            .child(ui::name(detail.to_owned(), 13., DIM)),
                    )
                    .when(meta.is_some_and(|t| t.star), |v| {
                        v.child(Icon::Star { filled: true }.draw(GOLD))
                    })
                    .child(action_button(
                        ("version", i),
                        if selected {
                            r.text("Selected", "当前版本")
                        } else {
                            r.text("Select", "选择")
                        },
                        tint,
                        Action::Hub(Version(i)),
                        !selected && !r.loading() && !r.recording(),
                        cx,
                    )),
            );
        }
        let detail = if let Some(t) = tone {
            let mut names = vec![t.board.name.clone()];
            for fx in t.board.pedals() {
                if let Some(file) = fx.file.as_deref().and_then(|p| p.file_name()) {
                    names.push(format!("{} · {}", fx.kind.name(), file.to_string_lossy()));
                }
            }
            names.join("   /   ")
        } else {
            r.text(
                "Older recording without a saved rig. Reamp to create a version.",
                "旧录音无快照，可离线换音色生成新版本。",
            )
            .to_owned()
        };
        let restore = action_button(
            "recall-rig",
            r.text("Restore rig", "恢复效果链"),
            GOLD,
            Action::Hub(RestoreTone),
            tone.is_some() && !r.loading() && !r.recording(),
            cx,
        );
        let hint = r.text(
            "Restores global locks too. Referenced model and IR files must be available.",
            "同时恢复全局锁定。请保留引用的模型和 IR 文件。",
        );
        let rig = group(Icon::Wave, &h.title(path), detail, GOLD)
            .id("rig-details")
            .child(restore)
            .tooltip(ui::tooltip(hint.to_owned()));
        let favorite = action_button(
            "version-star",
            Icon::Star { filled: star },
            if star { GOLD } else { DIM },
            Action::Hub(Star),
            editable,
            cx,
        );
        let note = ui::button(
            "version-note",
            r.text("Note", "备注"),
            FG,
            editable,
            cx.listener(|s, _, w, cx| s.open_prompt(Form::TakeNote, w, cx)),
        );
        let compare = button(
            "compare-versions",
            r.text("Mix & compare", "混音与对比"),
            MINT,
            Action::Hub(Show(HubPanel::Mixer)),
            cx,
        );
        let bar = row()
            .gap_2()
            .child(mono(
                format!("{:02} / {:02}", active + 1, versions.len()),
                13.,
                MINT,
            ))
            .child(label(
                r.text(
                    "Select two versions in turn for A/B",
                    "依次选择两个版本即可在混音台对比",
                ),
                12.,
                DIM,
            ))
            .child(div().flex_1())
            .child(favorite)
            .child(note)
            .child(compare);
        col().gap_3().child(rig).child(bar).child(list)
    }
}
