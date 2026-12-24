//! File selection, background catalog scans and the recording strip.
use super::*;
use gpui::{PathPromptOptions, Task};
use rifflumen::library::{self, Category};
use std::path::{Path, PathBuf};

#[derive(Default)]
pub(super) struct Files {
    pub(super) takes: bool,
    paths: Vec<PathBuf>,
    scan: Option<Task<()>>,
}

fn dry(path: &Path) -> bool {
    path.file_name().is_some_and(|name| {
        name.to_string_lossy()
            .to_ascii_lowercase()
            .ends_with("-dry.wav")
    })
}

impl Studio {
    pub(crate) fn choose_track(&mut self, cx: &mut Context<Self>) {
        if self.rig.session.transport().decoding()
            || self.rig.needs_recovery()
            || self.rig.loading()
            || self.rig.audition.is_some()
        {
            return;
        }
        let paths = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some(self.rig.text("Open backing track", "打开伴奏").into()),
        });
        cx.spawn(async move |this, cx| {
            let Ok(result) = paths.await else { return };
            let _ = this.update(cx, |studio, cx| match result {
                Ok(Some(paths)) => {
                    if let Some(path) = paths.first() {
                        studio.open_audio(path, false, cx)
                    }
                }
                Err(err) => studio.report(err.as_ref(), cx),
                Ok(None) => {}
            });
        })
        .detach();
    }

    fn open_audio(&mut self, path: &Path, reamp: bool, cx: &mut Context<Self>) {
        if let Err(e) = self.rig.load_audio(path, reamp) {
            self.report(e.as_ref(), cx);
        }
        self.sync(cx);
    }

    pub(super) fn scan_audio(&mut self, cx: &mut Context<Self>) {
        let home = self.rig.practice_home();
        let takes = self.practice.files.takes;
        let category = if takes {
            Category::Recording
        } else {
            Category::Backing
        };
        let scan = cx.background_spawn(async move {
            let mut paths = library::scan(&home, category)?;
            if takes {
                paths.reverse();
            }
            rifflumen::Result::Ok(paths)
        });
        let files = &mut self.practice.files;
        files.paths.clear();
        // Replacing the task cancels the previous result when switching tabs.
        files.scan = Some(cx.spawn(async move |this, cx| {
            let result = scan.await;
            let _ = this.update(cx, |studio, cx| {
                let files = &mut studio.practice.files;
                files.scan = None;
                match result {
                    Ok(paths) => files.paths = paths,
                    Err(err) => studio.report(err.as_ref(), cx),
                }
                cx.notify();
            });
        }));
        cx.notify();
    }

    fn file_row(&self, idx: usize, cx: &mut Context<Self>) -> Div {
        let r = &self.rig;
        let files = &self.practice.files;
        let Some(path) = files.paths.get(idx) else {
            return div();
        };
        let t = r.session.transport();
        let reamp = files.takes && dry(path);
        let selected = t.path() == Some(path) && t.reamp() == reamp;
        let enabled = !t.decoding() && !(files.takes && r.recording());
        let detail = if reamp {
            r.text("DRY  /  Reamp", "干声  /  重放至效果链")
        } else if files.takes {
            r.text("WET  /  Playback", "湿声  /  直接播放")
        } else {
            path.extension()
                .and_then(|s| s.to_str())
                .unwrap_or_default()
        };
        let name = path
            .file_stem()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        let file = path.clone();
        div().h(px(59.)).pb_1().child(
            row()
                .id(("audio", idx))
                .size_full()
                .px_2()
                .gap_2()
                .rounded_md()
                .when(selected, |v| v.bg(rgb(WARM)))
                .child(
                    col()
                        .min_w_0()
                        .flex_1()
                        .child(
                            ui::name_block(name.clone(), BODY, if selected { GOLD } else { FG })
                                .font_weight(gpui::FontWeight::SEMIBOLD),
                        )
                        .child(label(
                            detail.to_uppercase(),
                            11.,
                            if reamp { MINT } else { DIM },
                        )),
                )
                .when(self.show_hints(), |v| v.tooltip(ui::tooltip(name)))
                .when(!enabled, |v| v.opacity(0.55))
                .when(enabled, |v| {
                    v.cursor_pointer()
                        .hover(|s| s.bg(rgb(EDGE)))
                        .on_click(cx.listener(move |s, _, _, cx| s.open_audio(&file, reamp, cx)))
                }),
        )
    }

    pub(super) fn audio_library(&self, short: bool, narrow: bool, cx: &mut Context<Self>) -> Div {
        let r = &self.rig;
        let files = &self.practice.files;
        let takes = files.takes;
        let t = r.session.transport();
        let live = r.session.is_monitoring();
        let recording = r.recording();
        let mut tabs = ui::segments();
        for (tab, id, title) in [
            (false, "tracks", r.text("Tracks", "伴奏")),
            (true, "takes", r.text("Takes", "录音")),
        ] {
            let active = tab == takes;
            tabs = tabs.child(
                ui::button(
                    id,
                    title,
                    if active { FG } else { DIM },
                    true,
                    cx.listener(move |s, _, _, cx| {
                        s.practice.files.takes = tab;
                        s.scan_audio(cx);
                    }),
                )
                .px_0()
                .flex_1()
                .h(px(28.))
                .bg(rgb(if active { EDGE } else { BG })),
            );
        }
        let hint = if files.scan.is_some() {
            r.text("Scanning…", "正在扫描…")
        } else if takes {
            r.text("Completed takes appear here.", "录音完成后会显示在这里。")
        } else {
            r.text(
                "Add files to the tracks folder to list them here.",
                "将伴奏放入 tracks 目录，即可在这里浏览。",
            )
        };
        let has_latest = t.last_take().is_some();
        panel(short)
            .w(px(if narrow { 224. } else { 264. }))
            .h_full()
            .flex_shrink_0()
            .gap_3()
            .child(
                row()
                    .justify_between()
                    .child(ui::heading(
                        Icon::Library,
                        r.text("Practice", "练习室"),
                        BLUE,
                    ))
                    .child(
                        ui::button(
                            "refresh",
                            Icon::Refresh,
                            DIM,
                            true,
                            cx.listener(|s, _, _, cx| s.scan_audio(cx)),
                        )
                        .size(px(28.))
                        .bg(gpui::transparent_black())
                        .tooltip(ui::tooltip(r.text("Refresh", "刷新"))),
                    ),
            )
            .child(tabs)
            .child(
                col()
                    .flex_1()
                    .min_h_0()
                    .when(files.paths.is_empty(), |v| {
                        v.child(
                            col()
                                .items_center()
                                .justify_center()
                                .flex_1()
                                .gap_3()
                                .text_color(rgb(DIM))
                                .text_center()
                                .child(ui::emblem(
                                    if takes { Icon::Wave } else { Icon::Folder },
                                    SOFT,
                                ))
                                .text_size(px(13.))
                                .p_2()
                                .child(hint),
                        )
                    })
                    .when(!files.paths.is_empty(), |v| {
                        v.child(
                            gpui::uniform_list(
                                if takes { "take-files" } else { "track-files" },
                                files.paths.len(),
                                cx.processor(|s, indices: std::ops::Range<usize>, _, cx| {
                                    indices.map(|i| s.file_row(i, cx)).collect()
                                }),
                            )
                            .size_full(),
                        )
                    }),
            )
            .child(div().h(px(1.)).bg(rgb(EDGE)))
            .child(
                row()
                    .justify_between()
                    .child(strong(r.text("Recorder", "录音机"), 15., FG))
                    .child(mono("DRY + WET", 11., DIM)),
            )
            .child(
                action_button(
                    "record",
                    if recording {
                        Icon::Stop.shortcut(r.text("Stop recording", "结束录音"), "R")
                    } else {
                        Icon::Dot.shortcut(r.text("Record", "开始录音"), "R")
                    },
                    RED,
                    Action::PracticeCommand(Jam::Record),
                    live,
                    cx,
                )
                .when(live, |v| {
                    v.bg(rgb(if recording { DANGER_BG } else { 0x352529 }))
                }),
            )
            .child(action_button(
                "reamp",
                ui::shortcut(r.text("Reamp last take", "重放最近干声"), "Y"),
                MINT,
                Action::PracticeCommand(Jam::Reamp),
                has_latest && !recording && !t.decoding(),
                cx,
            ))
            .child(label(
                if live {
                    r.text("Mono dry + stereo wet", "单声道干声 + 立体声湿声")
                } else {
                    r.text("Space to monitor first", "按空格开启监听后可录音")
                },
                12.,
                DIM,
            ))
    }
}
