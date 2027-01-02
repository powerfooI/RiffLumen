use super::*;
use overlays::Form;
impl Studio {
    pub(super) fn take_mixer(&self, short: bool, cx: &mut Context<Self>) -> Div {
        let r = &self.rig;
        let h = &r.hub;
        let m = &h.mix;
        let Some(path) = h.selected.as_ref() else {
            return col();
        };
        let starred = h.take(path).is_some_and(|t| t.star);
        let idle = !r.loading() && !r.recording() && !r.session.transport().decoding();
        let mut strips = row().gap_2().flex_shrink_0();
        for (i, (title, detail, tint)) in [
            (
                r.text("Dry", "干声"),
                r.text("Direct input", "原始输入"),
                MINT,
            ),
            (
                r.text("Wet", "湿声"),
                r.text("Recorded FX", "录制音色"),
                GOLD,
            ),
            (r.text("Backing", "伴奏"), r.text("Music", "伴奏音轨"), BLUE),
            (
                r.text("Rhythm", "节拍"),
                r.text("Click or drums", "节拍器或鼓机"),
                LILAC,
            ),
        ]
        .into_iter()
        .take(if h.layered { 4 } else { 2 })
        .enumerate()
        {
            let active = m.gain(i) > 0.;
            let level = m.levels[i] as i16;
            strips = strips.child(
                ui::panel()
                    .flex_1()
                    .min_w_0()
                    .p_3()
                    .gap_2()
                    .when(short, |v| v.py_2().gap_1())
                    .child(
                        row()
                            .gap_2()
                            .child(
                                div()
                                    .size(px(7.))
                                    .bg(rgb(if active { tint } else { EDGE }))
                                    .rounded_full(),
                            )
                            .child(strong(title, 15., if active { tint } else { FG })),
                    )
                    .when(!short, |v| v.child(label(detail, 12., DIM)))
                    .child(
                        ui::slider(("level", i))
                            .label(r.text("Level", "音量"))
                            .range(0..=200)
                            .value(level)
                            .default_value(100)
                            .display(format!("{level}%"))
                            .accent(tint)
                            .on_change(cx.listener(move |s, &v, _, cx| {
                                s.apply(Action::Hub(Level(i, v)), cx)
                            })),
                    )
                    .child(
                        row()
                            .gap_1p5()
                            .child(
                                button(
                                    ("mute", i),
                                    r.text("Mute", "静音"),
                                    if m.mute[i] { RED } else { DIM },
                                    Action::Hub(Mute(i)),
                                    cx,
                                )
                                .flex_1()
                                .bg(rgb(if m.mute[i] {
                                    0x412a2e
                                } else {
                                    TILE
                                })),
                            )
                            .child(
                                button(
                                    ("solo", i),
                                    r.text("Solo", "独奏"),
                                    if m.solo[i] { GOLD } else { DIM },
                                    Action::Hub(Solo(i)),
                                    cx,
                                )
                                .flex_1()
                                .bg(rgb(if m.solo[i] {
                                    WARM
                                } else {
                                    TILE
                                })),
                            ),
                    ),
            );
        }
        let mut compare = row()
            .gap_2()
            .flex_shrink_0()
            .child(strong(r.text("Compare wet takes", "湿声对比"), 13., FG))
            .child(div().flex_1());
        for (i, letter) in ["A", "B"].into_iter().enumerate() {
            let slot = h.compare[i].as_ref();
            let color = if i == 0 { MINT } else { LILAC };
            compare = compare
                .child(button(
                    ("set-ab", i),
                    format!("{} {letter}", r.text("Set", "设为")),
                    if slot == Some(path) { color } else { DIM },
                    Action::Hub(Assign(i)),
                    cx,
                ))
                .child(
                    action_button(
                        ("play-ab", i),
                        format!(
                            "{} {letter}",
                            if h.listening.is_some_and(|(slot, _)| slot == i) {
                                r.text("Stop", "停止")
                            } else {
                                r.text("Play", "播放")
                            }
                        ),
                        color,
                        Action::Hub(Compare(i)),
                        idle && slot.is_some(),
                        cx,
                    )
                    .when_some(slot, |v, p| v.tooltip(ui::tooltip(h.title(p)))),
                );
        }
        let remove = if h.confirm {
            r.text("Move to trash?", "确认移到回收站")
        } else {
            r.text("Trash", "移到回收站")
        };
        let name = row()
            .gap_2()
            .child(ui::name(h.title(path), 16., FG).flex_1())
            .child(action_button(
                "versions",
                r.text("Versions", "音色版本"),
                BLUE,
                Action::Hub(Show(HubPanel::Versions)),
                idle,
                cx,
            ))
            .child(button(
                "star-take",
                Icon::Star { filled: starred },
                if starred { GOLD } else { DIM },
                Action::Hub(Star),
                cx,
            ))
            .child(ui::button(
                "rename-take",
                r.text("Rename", "重命名"),
                FG,
                idle,
                cx.listener(|s, _, w, cx| s.open_prompt(Form::TakeName, w, cx)),
            ))
            .child(action_button(
                "trash-take",
                remove,
                RED,
                Action::Hub(Trash),
                idle,
                cx,
            ));
        let offset = row()
            .gap_2()
            .child(Icon::Clock.draw(BLUE))
            .child(label(r.text("Advance guitar", "吉他提前量"), 13., DIM))
            .child(button(
                "reduce-offset",
                Icon::Minus,
                DIM,
                Action::Hub(Offset(-1)),
                cx,
            ))
            .child(mono(format!("{:+.2} ms", m.offset_ms), 13., FG))
            .child(button(
                "increase-offset",
                Icon::Plus,
                DIM,
                Action::Hub(Offset(1)),
                cx,
            ))
            .child(div().flex_1())
            .child(button(
                "reset-mix",
                r.text("Reset mix", "重置混音"),
                DIM,
                Action::Hub(Reset),
                cx,
            ));
        let playing = h.listening.is_some();
        let live = h.listening.is_some_and(|(slot, _)| slot == 2);
        let preview = row()
            .gap_2()
            .flex_shrink_0()
            .child(Icon::Wave.draw(if live { MINT } else { DIM }))
            .child(strong(
                r.text("Live mix", "实时混音"),
                14.,
                if live { MINT } else { FG },
            ))
            .child(
                ui::name(
                    if r.studio_writable() {
                        r.text(
                            "Adjust while listening. Changes save per take.",
                            "边听边调，每条录音的设置自动保存。",
                        )
                    } else {
                        r.text(
                            "Read-only library. Changes will not be saved.",
                            "资料库只读，本次调整不会保存。",
                        )
                    },
                    12.,
                    DIM,
                )
                .flex_1(),
            )
            .child(
                action_button(
                    "preview",
                    if playing {
                        r.text("Stop", "停止试听")
                    } else {
                        r.text("Listen", "试听混音")
                    },
                    MINT,
                    Action::Hub(Preview),
                    idle,
                    cx,
                )
                .bg(rgb(if live { 0x193b35 } else { TILE })),
            );
        let export = group(
            Icon::Folder,
            r.text("Export WAV", "导出 WAV"),
            r.text(
                "Stems use recorded levels before faders.",
                "分轨导出保留推子前的录制电平。",
            ),
            BLUE,
        )
        .when(short, |v| v.py_2())
        .child(action_button(
            "export-stems",
            r.text("Stems", "导出分轨"),
            BLUE,
            Action::Hub(Export(true)),
            idle,
            cx,
        ))
        .child(action_button(
            "export-mix",
            r.text("Mix", "导出混音"),
            MINT,
            Action::Hub(Export(false)),
            idle,
            cx,
        ));
        let note = r.text(
            "Guitar only. Choose 4 tracks in the recorder to include backing and rhythm.",
            "这条录音只有吉他。录音前选择四轨，即可同时录入伴奏和节拍。",
        );
        col()
            .gap(px(if short { 6. } else { 12. }))
            .flex_shrink_0()
            .child(name)
            .child(preview)
            .child(strips)
            .when(!h.layered && !short, |v| v.child(label(note, 12., DIM)))
            .child(offset)
            .child(div().h(px(1.)).bg(rgb(EDGE)))
            .child(
                group(
                    Icon::Wave,
                    &format!(
                        "{} ({})",
                        r.text("Reamp", "离线换音色"),
                        r.session.board().name
                    ),
                    r.text(
                        "Keep the original and compare a new wet take with A/B.",
                        "保留原录音，用当前效果链生成新湿声，自动设为 A/B。",
                    ),
                    GOLD,
                )
                .when(short, |v| v.py_2())
                .child(action_button(
                    "reamp-version",
                    if r.rendering() {
                        format!("{}%  (Esc)", h.rendered)
                    } else {
                        r.text("Render new take", "生成新版本").to_owned()
                    },
                    GOLD,
                    Action::Hub(Reamp),
                    idle && r.studio_writable(),
                    cx,
                )),
            )
            .child(compare)
            .child(export)
            .when_some(h.exported.as_ref(), |v, p| {
                let folder = format!(
                    "Exports/{}",
                    p.file_name().unwrap_or_default().to_string_lossy()
                );
                v.child(
                    row()
                        .gap_2()
                        .child(ui::name(folder, 12., DIM).flex_1())
                        .child(button(
                            "open-export",
                            r.text("Show in Finder", "打开目录"),
                            BLUE,
                            Action::Hub(Reveal(true)),
                            cx,
                        )),
                )
            })
    }

    fn project_details(&self, p: &crate::rig::Project, tone_id: impl Into<gpui::ElementId>) -> Div {
        let r = &self.rig;
        let time = |s: f32| format!("{:02}:{:02}", s as u32 / 60, s as u32 % 60);
        let (a, b) = p.region;
        let (position, range) = if b > a {
            (
                r.text("Passage", "片段"),
                format!("{} – {}", time(a), time(b)),
            )
        } else {
            (r.text("Position", "位置"), time(p.cue))
        };
        // Align the readouts across cards, leaving the remaining width to the tone name.
        let field = |title, value: String, width| {
            row()
                .gap_1p5()
                .min_w(px(width))
                .flex_shrink_0()
                .child(label(title, 12., DIM))
                .child(label(value, 14., FG))
        };
        row()
            .gap_5()
            .child(field(position, range, 148.))
            .child(field(r.text("Speed", "变速"), format!("{}%", p.speed), 84.))
            .child(field(
                r.text("Pitch", "移调"),
                format!("{:+} {}", p.pitch, r.text("st", "半音")),
                88.,
            ))
            .child(field(
                r.text("Tempo", "节拍"),
                format!("{} BPM", p.tempo),
                104.,
            ))
            .child(
                row()
                    .gap_1p5()
                    .min_w_0()
                    .flex_1()
                    .child(label(r.text("Tone", "音色"), 12., DIM))
                    .child(
                        ui::name(p.board.name.clone(), 14., FG)
                            .id(tone_id)
                            .tooltip(ui::tooltip(p.board.name.clone())),
                    ),
            )
    }

    pub(super) fn project_list(&self, cx: &mut Context<Self>) -> Div {
        let r = &self.rig;
        let h = &r.hub;
        let idle = !r.loading() && !r.recording() && !r.session.transport().decoding();
        let title = h
            .project_name()
            .unwrap_or(r.text("New session", "当前练习"));
        let guide = if r.session.transport().path().is_some() {
            format!(
                "{}  {}",
                r.text("Current tone", "当前音色"),
                r.session.board().name
            )
        } else {
            r.text(
                "Cue a backing track. Save your tone, speed, pitch, loop and playhead together.",
                "载入伴奏后，一起保存音色、速度、移调、循环和播放位置。",
            )
            .to_owned()
        };
        let header = group(Icon::Library, title, guide, MINT)
            .child(ui::button(
                "new-project",
                r.text("Save new", "新建存档"),
                MINT,
                idle,
                cx.listener(|s, _, w, cx| s.open_prompt(Form::ProjectName, w, cx)),
            ))
            .when(h.project.is_some(), |v| {
                v.child(action_button(
                    "update-project",
                    r.text("Update", "更新"),
                    GOLD,
                    Action::Hub(Update),
                    idle,
                    cx,
                ))
                .child(action_button(
                    "leave-project",
                    r.text("Leave", "退出存档"),
                    DIM,
                    Action::Hub(Detach),
                    idle,
                    cx,
                ))
            });
        let mut list = col().gap_2().flex_shrink_0();
        if let Some(p) = &h.prefs.resume {
            let count = h.resume_takes().count();
            let name = p.linked_project.as_ref().unwrap_or(&p.name);
            list = list.child(
                col()
                    .bg(rgb(SURFACE))
                    .rounded_lg()
                    .p_4()
                    .gap_2()
                    .child(
                        row()
                            .gap_2()
                            .child(Icon::Clock.draw(GOLD))
                            .child(strong(r.text("Last practice", "上次练习"), 14., GOLD))
                            .child(div().flex_1())
                            .child(action_button(
                                "forget-practice",
                                r.text("Dismiss", "隐藏"),
                                DIM,
                                Action::Hub(ForgetPractice),
                                idle && r.studio_writable(),
                                cx,
                            )),
                    )
                    .child(ui::name(name.clone(), 22., FG))
                    .child(self.project_details(p, "resume-tone"))
                    .child(
                        row()
                            .gap_2()
                            .child(action_button(
                                "resume-track",
                                r.text("Continue practice", "继续练习"),
                                MINT,
                                Action::Hub(Resume),
                                idle,
                                cx,
                            ))
                            .child(
                                ui::button(
                                    "relink-resume",
                                    r.text("Relink", "重新关联"),
                                    SILVER,
                                    idle && r.studio_writable(),
                                    cx.listener(|s, _, _, cx| {
                                        s.choose_backing(BackingTarget::Resume, cx)
                                    }),
                                )
                                .tooltip(ui::tooltip(p.track.display().to_string())),
                            )
                            .when(count > 0, |bar| {
                                bar.child(action_button(
                                    "latest-take",
                                    format!("{} ({count})", r.text("Latest take", "最近录音")),
                                    BLUE,
                                    Action::Hub(LastTake),
                                    idle,
                                    cx,
                                ))
                            }),
                    ),
            );
        }
        list = list.child(header);
        for (i, p) in h.prefs.projects.iter().enumerate().rev() {
            let file = p.track.file_name().unwrap_or_default().to_string_lossy();
            let active = h.project == Some(i);
            let mut actions = row()
                .gap_2()
                .child(
                    ui::button(
                        ("relink-project", i),
                        r.text("Relink & load", "重新关联并载入"),
                        BLUE,
                        idle,
                        cx.listener(move |s, _, _, cx| {
                            s.choose_backing(BackingTarget::Project(i), cx)
                        }),
                    )
                    .tooltip(ui::tooltip(p.track.display().to_string())),
                )
                .child(div().flex_1());
            for (id, title, form, color) in [
                (
                    "rename-project",
                    r.text("Rename", "重命名"),
                    Form::RenameProject(i),
                    FG,
                ),
                (
                    "copy-project",
                    r.text("Duplicate", "复制"),
                    Form::CopyProject(i),
                    FG,
                ),
                (
                    "delete-project",
                    r.text("Delete", "删除"),
                    Form::DeleteProject(i),
                    RED,
                ),
            ] {
                actions = actions.child(ui::button(
                    (id, i),
                    title,
                    color,
                    idle,
                    cx.listener(move |s, _, w, cx| s.open_prompt(form, w, cx)),
                ));
            }
            list = list.child(
                col()
                    .flex_shrink_0()
                    .rounded_lg()
                    .bg(rgb(SURFACE))
                    .px_4()
                    .py_2p5()
                    .gap_1p5()
                    .child(
                        row()
                            .gap_3()
                            .child(ui::emblem(Icon::Wave, if active { GOLD } else { BLUE }))
                            .child(
                                col()
                                    .flex_1()
                                    .min_w_0()
                                    .gap_0p5()
                                    .child(ui::name(p.name.clone(), 14., FG))
                                    .child(
                                        ui::name(file.into_owned(), 12., DIM)
                                            .id(("project-file", i))
                                            .tooltip(ui::tooltip(p.track.display().to_string())),
                                    ),
                            )
                            .when(active, |v| {
                                v.child(label(r.text("Active", "当前存档"), 12., GOLD))
                            })
                            .child(action_button(
                                ("open-project", i),
                                r.text("Recall", "载入"),
                                BLUE,
                                Action::Hub(Recall(i)),
                                idle,
                                cx,
                            )),
                    )
                    .child(self.project_details(p, ("project-tone", i)))
                    .child(actions),
            );
        }
        if h.project.is_some() {
            list = list.child(label(
                r.text(
                    "New takes are linked to the active project.",
                    "新录音会自动关联到当前存档。",
                ),
                12.,
                DIM,
            ));
            for (i, file) in h.related().enumerate() {
                let path = std::path::Path::new(file);
                list = list.child(
                    row()
                        .gap_2()
                        .child(Icon::Wave.draw(MINT))
                        .child(ui::name(h.title(path), 13., FG).flex_1())
                        .child(action_button(
                            ("related", i),
                            r.text("Mix", "混音"),
                            MINT,
                            Action::Hub(Related(i)),
                            idle,
                            cx,
                        )),
                );
            }
        }
        list
    }
}
