use super::*;

impl Studio {
    pub(super) fn recovery_page(&self, cx: &mut Context<Self>) -> Div {
        let r = &self.rig;
        let idle = !r.loading() && !r.recording();
        let mut page = col().gap_3().flex_shrink_0();
        for (repair, items, title, guide, action, color) in [
            (
                true,
                &r.hub.interrupted,
                r.text("Interrupted recordings", "中断的录音"),
                r.text(
                    "Recover up to the last point saved on every track. Active recordings are skipped.",
                    "所有音轨恢复到最后共同保存的位置。正在录制的文件不会出现在这里。",
                ),
                r.text("Recover", "恢复录音"),
                GOLD,
            ),
            (
                false,
                &r.hub.removed,
                r.text("Trash", "回收站"),
                r.text(
                    "Restore the full take to Recordings. Existing files are never replaced.",
                    "整组还原到录音列表，遇到同名文件会停止还原。",
                ),
                r.text("Restore", "还原"),
                MINT,
            ),
        ] {
            page = page
                .child(row().gap_2().child(strong(title, 15., FG)).child(mono(
                    format!("{:02}", items.len()),
                    13.,
                    color,
                )))
                .child(label(guide, 12., DIM));
            if items.is_empty() {
                page = page.child(
                    row()
                        .px_3()
                        .py_3()
                        .rounded_lg()
                        .bg(rgb(SURFACE))
                        .child(label(
                            if r.loading() {
                                r.text("Checking files…", "正在检查文件…")
                            } else if repair {
                                r.text("No interrupted recordings", "没有中断的录音")
                            } else {
                                r.text("Trash is empty", "回收站为空")
                            },
                            13.,
                            DIM,
                        )),
                );
            }
            for (i, file) in items.iter().enumerate() {
                let index=items.len()-i;
                let title=if repair {
                    format!("{} {index:02}",r.text("Unfinished take","未完成的录音"))
                }else{
                    r.hub.removed_title(file).map(str::to_owned).unwrap_or_else(||format!("{} {index:02}",r.text("Deleted take","已移除的录音")))
                };
                let detail = file
                    .with_extension("wav")
                    .file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .into_owned();
                let (id, cmd) = if repair {
                    ("repair", Repair(i))
                } else {
                    ("restore", Restore(i))
                };
                page = page.child(
                    group(Icon::Wave, &title, detail, color).child(action_button(
                        (id, i),
                        action,
                        color,
                        Action::Hub(cmd),
                        idle,
                        cx,
                    )),
                );
            }
        }
        page
    }
}
