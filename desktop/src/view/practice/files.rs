//! File selection, background catalog scans and the recording strip.
use super::*;
use gpui::{PathPromptOptions, Task};
use rifflumen::library::{self, Category};
use std::path::{Path, PathBuf};

#[derive(Default)]
pub(super) struct Files {
    pub(super) takes: bool,
    items: Vec<Item>,
    scan: Option<Task<()>>,
}

struct Item {
    path: PathBuf,
    wet: Option<PathBuf>,
}

pub(super) fn dry(path: &Path) -> bool {
    path.file_name().is_some_and(|name| {
        name.to_string_lossy()
            .to_ascii_lowercase()
            .ends_with("-dry.wav")
    })
}

// A missing partner is still playable. Match the full path so two sessions
// in different folders with the same file stem stay separate.
fn entries(mut paths: Vec<PathBuf>, takes: bool) -> Vec<Item> {
    if takes {
        paths.sort();
    }
    let mut paths = paths.into_iter().peekable();
    let mut items = Vec::new();
    while let Some(path) = paths.next() {
        let wet = if takes && dry(&path) {
            paths.next_if(|other| {
                let stem = path.file_stem().unwrap().to_string_lossy();
                let expected = format!("{}-wet.wav", &stem[..stem.len() - 4]);
                path.parent() == other.parent()
                    && other
                        .file_name()
                        .is_some_and(|n| n.eq_ignore_ascii_case(&expected))
            })
        } else {
            None
        };
        items.push(Item { path, wet });
    }
    if takes {
        items.reverse();
    }
    items
}

impl Studio {
    pub(super) fn drop_backing(&mut self, paths: &[PathBuf], cx: &mut Context<Self>) {
        if self.rig.needs_recovery() || self.rig.loading() || self.rig.audition.is_some() {
            return;
        }
        let r = &mut self.rig;
        let result = match paths {
            [path] if Category::Backing.accepts(path) => {
                let home = r.practice_home();
                if r.recording() && path.starts_with(home.join("takes")) {
                    Err(rifflumen::Diagnostic::RecordingActive.into())
                } else {
                    r.session.import_backing(path.clone(), &home)
                }
            }
            _ => Err(r
                .text(
                    "Drop one audio file at a time (WAV, MP3, FLAC, OGG, M4A, AAC).",
                    "请拖入单个 WAV、MP3、FLAC、OGG、M4A 或 AAC 文件。",
                )
                .into()),
        };
        match result {
            Ok(()) => r.message.clear(),
            Err(err) => self.report(err.as_ref(), cx),
        }
        self.sync(cx);
    }

    pub(crate) fn audio_loaded(&mut self, cx: &mut Context<Self>) {
        let Some(path) = self.rig.session.transport().path() else {
            return;
        };
        let home = self.rig.practice_home();
        let takes = path.starts_with(home.join("takes"));
        let files = &mut self.practice.files;
        let listed = files
            .items
            .iter()
            .any(|entry| entry.path == path || entry.wet.as_deref() == Some(path));
        let imported = !listed && path.starts_with(home.join("tracks"));
        if self.rig.page == Page::Practice && (files.takes != takes || !listed) {
            files.takes = takes;
            self.scan_audio(cx);
        }
        // A take tile is a Play command. Opening a backing file while stopped
        // only cues it. Live playback is already started by poll_track.
        if takes && !self.rig.session.is_monitoring() && !self.rig.session.transport().reamp() {
            if let Err(err) = self.rig.session.playback(Playback::Toggle) {
                self.report(err.as_ref(), cx);
            }
        }
        if imported && self.rig.browser.category == Category::Backing {
            if let Err(e) = self.rig.act(Action::Refresh) {
                self.report(e.as_ref(), cx);
            }
        }
    }

    pub(crate) fn choose_track(&mut self, cx: &mut Context<Self>) {
        self.choose_backing(BackingTarget::Open, cx)
    }
    pub(in crate::view) fn choose_backing(
        &mut self,
        target: BackingTarget,
        cx: &mut Context<Self>,
    ) {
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
                        let result = match target {
                            BackingTarget::Open => return studio.open_audio(path, false, cx),
                            BackingTarget::Project(i) => studio.rig.relink_project(i, path.clone()),
                            BackingTarget::Resume => studio.rig.relink_resume(path.clone()),
                        };
                        if let Err(e) = result {
                            studio.report(e.as_ref(), cx)
                        }
                        studio.sync(cx);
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
            use rifflumen::practice::record::recovery;
            let interrupted = recovery::interrupted(&home.join("takes"))?;
            if takes {
                paths.retain(|p| !recovery::pending(p));
            }
            rifflumen::Result::Ok((entries(paths, takes), interrupted))
        });
        let files = &mut self.practice.files;
        files.items.clear();
        // Replacing the task cancels the previous result when switching tabs.
        files.scan = Some(cx.spawn(async move |this, cx| {
            let result = scan.await;
            let _ = this.update(cx, |studio, cx| {
                let files = &mut studio.practice.files;
                files.scan = None;
                match result {
                    Ok((mut paths, interrupted)) => {
                        if studio.rig.page == Page::Practice {
                            studio.rig.hub.interrupted = interrupted;
                        }
                        if takes {
                            paths.sort_by_key(|item| {
                                !studio.rig.hub.take(&item.path).is_some_and(|t| t.star)
                            });
                        }
                        files.items = paths;
                    }
                    Err(err) => studio.report(err.as_ref(), cx),
                }
                cx.notify();
            });
        }));
        cx.notify();
    }

    fn take_row(&self, idx: usize, item: &Item, cx: &mut Context<Self>) -> Div {
        let r = &self.rig;
        let t = r.session.transport();
        let enabled = !t.decoding() && !r.recording();
        let original = dry(&item.path).then_some(&item.path);
        let wet = if original.is_some() {
            item.wet.as_ref()
        } else {
            Some(&item.path)
        };
        let stem = item.path.file_stem().unwrap_or_default().to_string_lossy();
        let title = if stem
            .split('-')
            .next()
            .is_some_and(|s| s.len() == 13 && s.parse::<u64>().is_ok())
        {
            format!(
                "{} {:02}",
                r.text("Take", "录音"),
                self.practice.files.items.len() - idx
            )
        } else {
            stem.trim_end_matches("-dry")
                .trim_end_matches("-wet")
                .to_string()
        };
        let meta = r.hub.take(&item.path);
        let title = meta
            .filter(|t| !t.name.is_empty())
            .map_or(title, |t| t.name.clone());
        let file = item.path.clone();
        let mut pair = row().gap_1p5();
        for (id, path, title, subtitle, tint) in [
            (
                "dry",
                original,
                r.text("Dry", "原始干声"),
                r.text("No effects", "无效果"),
                MINT,
            ),
            (
                "wet",
                wet,
                r.text("Wet", "录制湿声"),
                r.text("As recorded", "录制时的音色"),
                GOLD,
            ),
        ] {
            let Some(path) = path else { continue };
            let active = !t.reamp() && t.path() == Some(path);
            let icon = if active && r.playing() {
                Icon::Pause
            } else {
                Icon::Play
            };
            let file = path.clone();
            pair = pair.child(
                col()
                    .id((id, idx))
                    .min_w_0()
                    .flex_1()
                    .h(px(50.))
                    .gap_0p5()
                    .rounded_md()
                    .items_center()
                    .justify_center()
                    .bg(rgb(if active {
                        if id == "dry" {
                            0x183c34
                        } else {
                            WARM
                        }
                    } else {
                        TILE
                    }))
                    .border_1()
                    .border_color(rgb(if active { tint } else { TILE }))
                    .child(row().gap_1().child(icon.draw(tint)).child(strong(
                        title,
                        13.,
                        if active { tint } else { FG },
                    )))
                    .child(label(subtitle, 11., if active { tint } else { DIM }))
                    .when(!enabled, |v| v.opacity(0.5))
                    .when(enabled, |v| {
                        v.cursor_pointer()
                            .hover(move |s| s.border_color(rgb(tint)))
                            .on_click(cx.listener(move |s, _, _, cx| {
                                if active {
                                    s.apply(
                                        Action::PracticeCommand(Jam::Play(Playback::Toggle)),
                                        cx,
                                    );
                                } else {
                                    s.open_audio(&file, false, cx);
                                }
                            }))
                    }),
            );
        }
        let selected =
            t.path() == Some(&item.path) || wet.is_some_and(|path| t.path() == Some(path));
        col().w_full().h(px(139.)).pb_2().child(
            col()
                .size_full()
                .bg(rgb(WELL))
                .rounded_lg()
                .p_2()
                .gap_1p5()
                .child(
                    row()
                        .gap_2()
                        .child(
                            ui::name(
                                title,
                                12.,
                                if meta.is_some_and(|t| t.star) {
                                    GOLD
                                } else if selected {
                                    FG
                                } else {
                                    DIM
                                },
                            )
                            .min_w_0()
                            .id(("take-name", idx))
                            .tooltip(ui::tooltip(
                                item.path
                                    .file_name()
                                    .unwrap_or_default()
                                    .to_string_lossy()
                                    .into_owned(),
                            )),
                        )
                        .child(div().flex_1())
                        .when(original.is_some() && wet.is_some(), |v| {
                            v.child(
                                ui::button(
                                    ("mix-take", idx),
                                    r.text("Mix", "混音"),
                                    MINT,
                                    enabled,
                                    cx.listener(move |s, _, _, cx| {
                                        if let Err(e) = s.rig.select_take(file.clone()) {
                                            s.report(e.as_ref(), cx);
                                        }
                                        s.sync(cx);
                                    }),
                                )
                                .h(px(20.))
                                .px_2(),
                            )
                        }),
                )
                .child(pair)
                .when_some(original, |v, path| {
                    let file = path.clone();
                    let active = t.reamp() && t.path() == Some(path);
                    v.child(
                        ui::button(
                            ("reamp-take", idx),
                            Icon::Sliders
                                .before(r.text("Dry through current rig", "干声通过当前效果链")),
                            if active { LILAC } else { SILVER },
                            enabled,
                            cx.listener(move |s, _, _, cx| s.open_audio(&file, true, cx)),
                        )
                        .h(px(30.))
                        .px_0()
                        .when(active, |v| v.bg(rgb(0x332c46))),
                    )
                }),
        )
    }

    fn file_row(&self, idx: usize, cx: &mut Context<Self>) -> Div {
        let r = &self.rig;
        let files = &self.practice.files;
        let Some(item) = files.items.get(idx) else {
            return div();
        };
        if files.takes {
            return self.take_row(idx, item, cx);
        }
        let path = &item.path;
        let t = r.session.transport();
        let selected = t.path() == Some(path);
        let enabled = !t.decoding();
        let detail = path
            .extension()
            .and_then(|s| s.to_str())
            .unwrap_or_default();
        let name = path
            .file_stem()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        let file = path.clone();
        div().w_full().h(px(59.)).pb_1().child(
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
                        .child(label(detail.to_uppercase(), 11., DIM)),
                )
                .when(self.show_hints(), |v| v.tooltip(ui::tooltip(name)))
                .when(!enabled, |v| v.opacity(0.55))
                .when(enabled, |v| {
                    v.cursor_pointer()
                        .hover(|s| s.bg(rgb(EDGE)))
                        .on_click(cx.listener(move |s, _, _, cx| s.open_audio(&file, false, cx)))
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
            (false, "tracks", r.text("Backing", "伴奏库")),
            (true, "takes", r.text("Recordings", "录音")),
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
                "Drop a song here to add a copy to your backing library.",
                "将音频拖到这里，即可复制到伴奏库。",
            )
        };
        let has_latest = t.last_take().is_some();
        panel(short)
            .w(px(if narrow { 236. } else { 280. }))
            .h_full()
            .flex_shrink_0()
            .gap_3()
            .child(
                row()
                    .gap_1()
                    .child(ui::heading(
                        Icon::Library,
                        r.text("Practice", "练习室"),
                        BLUE,
                    ))
                    .child(div().flex_1())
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
                        .when(self.show_hints(), |v| {
                            v.tooltip(ui::tooltip(r.text("Refresh", "刷新")))
                        }),
                    )
                    .child(self.more_button(More::Practice, cx))
                    .child(toolbar_divider())
                    .child(self.toolbar_button(
                        "close-practice",
                        Icon::Close,
                        Action::Back,
                        r.text("Close practice", "关闭练习室"),
                        Some("Esc"),
                        cx,
                    )),
            )
            .when_some(r.hub.project_name(), |v, name| {
                v.child(
                    button(
                        "projects",
                        Icon::Folder,
                        GOLD,
                        Action::Hub(Command::Show(HubPanel::Projects)),
                        cx,
                    )
                    .w_full()
                    .h(px(26.))
                    .px_2()
                    .child(ui::name(name.to_owned(), 12., FG).flex_1())
                    .child(Icon::Right.draw(DIM))
                    .when(self.show_hints(), |v| {
                        v.tooltip(ui::tooltip(name.to_owned()))
                    }),
                )
            })
            .child(tabs)
            .when(!r.hub.interrupted.is_empty(), |v| {
                let n = r.hub.interrupted.len();
                let title = format!(
                    "{}  ({n})",
                    r.text("Interrupted takes", "录音中断，点击恢复")
                );
                v.child(
                    button(
                        "show-recovery",
                        Icon::Right.after(title),
                        GOLD,
                        Action::Hub(Command::Show(HubPanel::Recovery)),
                        cx,
                    )
                    .h(px(28.))
                    .px_2()
                    .justify_between(),
                )
            })
            .when(!takes && !files.items.is_empty(), |v| {
                v.child(label(
                    r.text("Drop audio here to add a copy", "拖入音频，复制到伴奏库"),
                    12.,
                    DIM,
                ))
            })
            .child(
                col()
                    .flex_1()
                    .min_h_0()
                    .when(files.items.is_empty(), |v| {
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
                    .when(!files.items.is_empty(), |v| {
                        v.child(
                            gpui::uniform_list(
                                if takes { "take-files" } else { "track-files" },
                                files.items.len(),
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
                    .child(
                        action_button(
                            "layers",
                            if r.hub.prefs.layers {
                                r.text("4 tracks", "四轨")
                            } else {
                                r.text("Guitar only", "仅吉他")
                            },
                            if r.hub.prefs.layers { MINT } else { BLUE },
                            Action::Hub(Command::Layers),
                            !recording,
                            cx,
                        )
                        .h(px(24.))
                        .px_2()
                        .tooltip(ui::tooltip(
                            r.text("Include backing and rhythm", "同时录制伴奏和节拍"),
                        )),
                    ),
            )
            .when(live || t.reamp(), |v| {
                v.child(self.tone_context(r.text("Tone", "音色")))
            })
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
                ui::shortcut(r.text("Reamp last take", "最近干声过效果链"), "Y"),
                MINT,
                Action::PracticeCommand(Jam::Reamp),
                has_latest && !recording && !t.decoding(),
                cx,
            ))
            .child(label(
                if live && r.hub.prefs.layers {
                    r.text("Dry, wet, backing and rhythm", "干声、湿声、伴奏和节拍")
                } else if live {
                    r.text("Dry and wet, no backing", "分录干声与湿声，不含伴奏")
                } else {
                    r.text(
                        "Monitoring required to record",
                        "录音需开启监听，回放无需开启",
                    )
                },
                12.,
                DIM,
            ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn takes_group_by_recording_but_keep_single_files_and_library_tracks() {
        let paths: Vec<PathBuf> = [
            "1-dry.wav",
            "1-wet.wav",
            "2-dry.wav",
            "3-loop-wet.wav",
            "other/2-wet.wav",
        ]
        .into_iter()
        .map(PathBuf::from)
        .collect();
        let takes = entries(paths.clone(), true);
        assert_eq!(takes.len(), 4);
        assert_eq!(takes[3].path, paths[0]);
        assert_eq!(takes[3].wet.as_ref(), Some(&paths[1]));
        assert!(takes[..3].iter().all(|s| s.wet.is_none()));
        assert_eq!(entries(paths, false).len(), 5);
    }
}
