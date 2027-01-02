//! File selection, background catalog scans and the recording strip.
mod takes;
use super::*;
use gpui::{ListAlignment, ListState, PathPromptOptions, Task};
use rifflumen::library::{self, Category};
use std::path::{Path, PathBuf};

pub(super) struct Files {
    pub(super) takes: bool,
    items: Vec<Item>,
    scan: Option<Task<()>>,
    list: ListState,
    expanded: Option<usize>,
    reveal_expanded: bool,
    recorder_open: bool,
}

impl Default for Files {
    fn default() -> Self {
        Self {
            takes: false,
            items: vec![],
            scan: None,
            list: ListState::new(0, ListAlignment::Top, px(120.)),
            expanded: None,
            reveal_expanded: false,
            recorder_open: false,
        }
    }
}

struct Item {
    path: PathBuf,
    wet: Option<PathBuf>,
    info: takes::Info,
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
        let info = if takes {
            takes::Info::read(&path, wet.as_deref(), items.len() + 1)
        } else {
            Default::default()
        };
        items.push(Item { path, wet, info });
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
        // A take preview is a Play command. Opening a backing file while stopped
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
        files.expanded = None;
        files.reveal_expanded = false;
        files.list.reset(0);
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
                            paths.sort_by_cached_key(|item| {
                                !studio
                                    .rig
                                    .recording_info(&item.path)
                                    .is_some_and(|t| t.star)
                            });
                        }
                        files.list.reset(paths.len());
                        files.items = paths;
                    }
                    Err(err) => studio.report(err.as_ref(), cx),
                }
                cx.notify();
            });
        }));
        cx.notify();
    }

    fn file_row(&mut self, idx: usize, cx: &mut Context<Self>) -> Div {
        let r = &self.rig;
        let files = &self.practice.files;
        let Some(item) = files.items.get(idx) else {
            return div();
        };
        if files.takes {
            let row = self.take_row(idx, item, cx);
            if files.expanded == Some(idx) && files.reveal_expanded {
                // Request once with the measured height. Keep scrolling freely afterwards.
                self.practice.files.reveal_expanded = false;
                return row.on_children_prepainted(|children, window, _| {
                    if let Some(&bounds) = children.first() {
                        window.request_autoscroll(bounds);
                    }
                });
            }
            return row;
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
        let mut tabs = ui::segments();
        for (tab, id, title) in [
            (
                false,
                "tracks",
                r.text(if narrow { "Tracks" } else { "Backing" }, "伴奏库"),
            ),
            (
                true,
                "takes",
                r.text(if narrow { "Takes" } else { "Recordings" }, "录音"),
            ),
        ] {
            let active = tab == takes;
            tabs = tabs.child(
                ui::button(
                    id,
                    title,
                    if active { FG } else { DIM },
                    true,
                    cx.listener(move |s, _, _, cx| {
                        if s.practice.files.takes != tab {
                            s.practice.files.takes = tab;
                            s.scan_audio(cx);
                        }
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
        ui::panel()
            .w(px(if narrow { 236. } else { 280. }))
            .h_full()
            .p(px(if short { 10. } else { 12. }))
            .flex_shrink_0()
            .gap_2()
            .child(
                row()
                    .gap_0p5()
                    .child(tabs.min_w_0().flex_1().mr_1())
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
                            gpui::list(
                                files.list.clone(),
                                cx.processor(|s, i, _, cx| s.file_row(i, cx).into_any_element()),
                            )
                            .size_full(),
                        )
                    }),
            )
            .child(ui::divider())
            .child(self.recorder(cx))
    }

    fn recorder(&self, cx: &mut Context<Self>) -> Div {
        let r = &self.rig;
        let t = r.session.transport();
        let live = r.session.is_monitoring();
        let recording = r.recording();
        let open = self.practice.files.recorder_open;
        let layers = r.hub.prefs.layers;
        let mode = if layers {
            r.text("4 tracks", "四轨")
        } else {
            r.text("Guitar only", "仅吉他")
        };
        let mode_hint = |four| {
            if four {
                r.text(
                    "Four tracks capture dry guitar, wet guitar, backing and rhythm",
                    "四轨模式分别录制干声、湿声、伴奏和节拍",
                )
            } else {
                r.text(
                    "Record only dry and wet guitar on separate tracks",
                    "仅录制吉他的干声和湿声，分轨保存，不含伴奏",
                )
            }
        };
        let settings = ui::button(
            "recorder-settings",
            Icon::vertical(!open).after(if open {
                r.text("Options", "录音设置")
            } else {
                mode
            }),
            if layers { MINT } else { BLUE },
            true,
            cx.listener(|s, _, _, cx| {
                let files = &mut s.practice.files;
                files.recorder_open = !files.recorder_open;
                cx.notify();
            }),
        )
        // Keep Record in the same place when changing mode or opening options.
        .w(px(96.))
        .px_0()
        .tooltip(ui::tooltip(if open {
            r.text("Hide recorder settings", "收起录音设置")
        } else {
            r.text("Recording mode and reamp", "录音模式与干声重放")
        }));
        let (icon, title) = if recording {
            (Icon::Stop, r.text("Stop", "结束录音"))
        } else {
            (Icon::Dot, r.text("Record", "开始录音"))
        };
        let hint = if live {
            title
        } else {
            r.text("Enable monitoring to record", "开启监听后可录音")
        };
        let record = action_button(
            "record",
            icon.before(title),
            RED,
            Action::PracticeCommand(Jam::Record),
            live,
            cx,
        )
        .flex_1()
        .px_0()
        .tooltip(ui::shortcut_tooltip(
            format!("{hint}\n{}", mode_hint(layers)),
            "R",
        ))
        .when(live, |v| {
            v.bg(rgb(if recording { DANGER_BG } else { 0x352529 }))
        });

        col()
            .flex_shrink_0()
            .gap_2()
            .when(open, |v| {
                let mut modes = ui::segments();
                for (four, title) in [
                    (false, r.text("Guitar only", "仅吉他")),
                    (true, r.text("4 tracks", "四轨")),
                ] {
                    let active = layers == four;
                    modes = modes.child(
                        ui::button(
                            ("layers", usize::from(four)),
                            title,
                            if active { FG } else { DIM },
                            !recording,
                            cx.listener(move |s, _, _, cx| {
                                if s.rig.hub.prefs.layers != four {
                                    s.apply(Action::Hub(Command::Layers), cx);
                                }
                            }),
                        )
                        .px_0()
                        .flex_1()
                        .h(px(26.))
                        .bg(rgb(if active { EDGE } else { WELL }))
                        .tooltip(ui::tooltip(mode_hint(four))),
                    );
                }
                v.child(modes).child(
                    action_button(
                        "reamp",
                        ui::shortcut(r.text("Reamp last take", "最近干声过效果链"), "Y"),
                        MINT,
                        Action::PracticeCommand(Jam::Reamp),
                        t.last_take().is_some() && !recording && !t.decoding(),
                        cx,
                    )
                    .h(px(28.)),
                )
            })
            .when(live || t.reamp(), |v| {
                v.child(self.tone_context(r.text("Tone", "音色")))
            })
            .child(row().gap_1p5().child(record).child(settings))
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
