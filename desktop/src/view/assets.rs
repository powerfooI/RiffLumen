//! Cabinet and model placement. Browsing alone never changes the live tone.
use super::*;
use gpui::PathPromptOptions;

impl Studio {
    pub(super) fn import_asset(&mut self, cx: &mut Context<Self>) {
        let category = self.rig.browser.category;
        let paths = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some(self.rig.text("Import", "导入").into()),
        });
        cx.spawn(async move |this, cx| {
            let Ok(result) = paths.await else { return };
            let _ = this.update(cx, |s, cx| match result {
                Ok(Some(paths)) if s.rig.browser.category == category => {
                    if let Some(path) = paths.into_iter().next() {
                        if let Err(e) = s.rig.import_file(path) {
                            s.report(e.as_ref(), cx);
                        }
                        s.sync(cx);
                    }
                }
                Err(err) => s.report(err.as_ref(), cx),
                _ => {}
            });
        })
        .detach();
    }

    pub(super) fn asset_panel(&self, slot: Slot, replace: bool, cx: &mut Context<Self>) -> Div {
        let r = &self.rig;
        let board = r.session.board();
        let Some(kind) = r.browser.kind() else {
            return col();
        };
        let name = r
            .asset
            .as_ref()
            .and_then(|p| p.file_name())
            .map(|n| n.to_string_lossy().into_owned());
        let is_ir = kind == Kind::Ir;
        let accent = if is_ir { LILAC } else { GOLD };
        let current = slot.pedal(board);
        let after = board.lanes[slot.lane].len() == slot.index;
        let target = if replace {
            format!(
                "{}  {}",
                r.text("Replace", "替换"),
                current.map_or("—", |p| p.kind.name())
            )
        } else if after {
            r.text("End of path", "链尾添加").into()
        } else {
            format!(
                "{}  {}",
                r.text("Insert before", "插入到此模块前"),
                current.map_or("—", |p| p.kind.name())
            )
        };
        let can_use = name.is_some() && !r.loading();
        let live = r.session.is_monitoring() && !r.session.bypassed() && !r.session.muted();
        let bypassed = replace && current.is_some_and(|p| !p.enabled);
        let hint = if bypassed {
            r.text(
                "Enable the target pedal to audition.",
                "请先启用目标效果器再试听。",
            )
        } else if !live {
            r.text(
                "Monitor with mute and bypass off to audition.",
                "开启监听并关闭静音、旁通后可试听。",
            )
        } else {
            r.text("Audition, then keep or revert.", "试听后可保留或恢复。")
        };
        col()
            .size_full()
            .px_5()
            .py_4()
            .justify_between()
            .child(
                row()
                    .gap_3()
                    .child(strong(
                        if is_ir {
                            r.text("Cabinet IR", "箱体 IR")
                        } else {
                            r.text("NAM model", "NAM 模型")
                        },
                        17.,
                        accent,
                    ))
                    .child(mono(if is_ir { "WAV" } else { "NAM" }, 11., DIM))
                    .child(div().flex_1())
                    .when(is_ir, |v| {
                        v.child(button(
                            "mix",
                            r.text("Dual IR", "双 IR"),
                            LILAC,
                            Action::Cabinet(crate::rig::CabCommand::Open),
                            cx,
                        ))
                    })
                    .child(ui::button(
                        "import-file",
                        r.text("Import…", "导入文件…"),
                        FG,
                        !r.loading(),
                        cx.listener(|s, _, _, cx| s.import_asset(cx)),
                    ))
                    .child(button(
                        "asset-close",
                        Icon::Close.before("Esc"),
                        DIM,
                        Action::Back,
                        cx,
                    )),
            )
            .child(
                row()
                    .gap_3()
                    .px_4()
                    .h(px(68.))
                    .rounded_lg()
                    .bg(rgb(RECESSED))
                    .child(ui::pedal_icon(art::shape(kind), accent, true))
                    .child(
                        col()
                            .flex_1()
                            .min_w_0()
                            .child(
                                strong(
                                    name.unwrap_or_else(|| {
                                        r.text(
                                            "Select a file in the library",
                                            "在左侧资源库中选择文件",
                                        )
                                        .to_owned()
                                    }),
                                    15.,
                                    FG,
                                )
                                .truncate(),
                            )
                            .child(label(target, 12., DIM).truncate()),
                    )
                    .child(mono(
                        format!("{}  {:02}", LANES[slot.lane], slot.index + 1),
                        13.,
                        accent,
                    ))
                    .child(action_button(
                        "to-left",
                        Icon::Left,
                        FG,
                        Action::AssetTarget(
                            Slot {
                                index: slot.index.saturating_sub(1),
                                ..slot
                            },
                            replace,
                        ),
                        slot.index > 0,
                        cx,
                    ))
                    .child(action_button(
                        "to-right",
                        Icon::Right,
                        FG,
                        Action::AssetTarget(
                            Slot {
                                index: slot.index + 1,
                                ..slot
                            },
                            replace,
                        ),
                        slot.index + usize::from(replace) < board.lanes[slot.lane].len(),
                        cx,
                    ))
                    .child(action_button(
                        "change-asset-mode",
                        if replace {
                            r.text("Insert instead", "改为插入")
                        } else {
                            r.text("Replace instead", "改为替换")
                        },
                        BLUE,
                        Action::AssetTarget(slot, !replace),
                        !after,
                        cx,
                    )),
            )
            .child(
                row()
                    .gap_2()
                    .child(label(hint, 12., DIM).flex_1().min_w_0().truncate())
                    .child(action_button(
                        "preview-file",
                        r.text("Audition", "试听"),
                        MINT,
                        Action::UseAsset(true),
                        can_use && live && !bypassed,
                        cx,
                    ))
                    .child(
                        action_button(
                            "apply-file",
                            r.text("Apply", "应用"),
                            GOLD,
                            Action::UseAsset(false),
                            can_use,
                            cx,
                        )
                        .when(can_use, |v| v.bg(rgb(WARM))),
                    ),
            )
    }

    pub(super) fn audition_dialog(&self, cx: &mut Context<Self>) -> Div {
        let r = &self.rig;
        let name = r
            .asset
            .as_ref()
            .and_then(|p| p.file_name())
            .unwrap_or_default()
            .to_string_lossy();
        let name = if r.cab.is_some() {
            std::borrow::Cow::Borrowed(r.text("Cabinet mix", "箱体混合"))
        } else {
            name
        };
        ui::dialog(
            ui::dialog_panel()
                .child(strong(r.text("Auditioning", "正在试听"), 17., MINT))
                .child(strong(name.into_owned(), 16., FG).truncate())
                .child(label(
                    r.text(
                        "Keep this sound or return to the current preset.",
                        "保留这个音色，或恢复当前预设。",
                    ),
                    13.,
                    DIM,
                ))
                .child(
                    row()
                        .gap_2()
                        .child(button(
                            "preview-mute",
                            if r.session.muted() {
                                r.text("M  Unmute", "M  取消静音")
                            } else {
                                r.text("M  Mute", "M  静音")
                            },
                            RED,
                            Action::Mute,
                            cx,
                        ))
                        .child(div().flex_1())
                        .child(button(
                            "revert",
                            Icon::Undo.after("Esc"),
                            DIM,
                            Action::EndAudition(false),
                            cx,
                        ))
                        .child(button(
                            "keep",
                            Icon::Return.before(r.text("Keep", "保留")),
                            GOLD,
                            Action::EndAudition(true),
                            cx,
                        )),
                ),
        )
    }
}
