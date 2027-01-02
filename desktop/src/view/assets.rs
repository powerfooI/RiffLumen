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
        let info = r.model_info();
        let mismatch = info
            .and_then(|m| m.sample_rate)
            .is_some_and(|hz| hz != r.session.format().rate as f64);
        let full = info.is_some_and(|m| m.kind() == "Full Rig");
        let double = full
            && board.lanes.iter().enumerate().any(|(lane, path)| {
                (lane == slot.lane || lane == 2)
                    && path.iter().enumerate().any(|(i, fx)| {
                        fx.enabled
                            && (lane != slot.lane || i >= slot.index + usize::from(replace))
                            && matches!(fx.kind, Kind::Ir | Kind::Speaker | Kind::V30)
                    })
            });
        let can_use = name.is_some() && !r.loading() && !mismatch;
        let live = r.session.is_monitoring() && !r.session.bypassed() && !r.session.muted();
        let bypassed = replace && current.is_some_and(|p| !p.enabled);
        let hint = if mismatch {
            r.text(
                "Sample rate mismatch. Check Studio settings (F4).",
                "采样率不匹配，请检查工作室设置（F4）。",
            )
        } else if double {
            r.text(
                "Full Rig with a second cabinet. Check routing.",
                "Full Rig 后还有箱体，请检查信号链。",
            )
        } else if bypassed {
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
            .py_2()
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
                    .when(!is_ir, |v| {
                        v.child(button(
                            "prev-nam",
                            Icon::Left,
                            FG,
                            Action::StepModel(false),
                            cx,
                        ))
                        .child(button(
                            "next-nam",
                            Icon::Right,
                            FG,
                            Action::StepModel(true),
                            cx,
                        ))
                        .child(ui::button(
                            "tag-model",
                            r.text("Tags", "标签"),
                            BLUE,
                            can_use || mismatch,
                            cx.listener(|s, _, w, cx| {
                                s.open_prompt(super::overlays::Form::ModelTags, w, cx)
                            }),
                        ))
                        .child(button(
                            "match-nam",
                            if r.match_preview {
                                r.text("Match ✓", "匹配 ✓")
                            } else {
                                r.text("Match level", "试听匹配")
                            },
                            if r.match_preview { MINT } else { DIM },
                            Action::MatchPreview,
                            cx,
                        ))
                    })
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
                    .child(self.close_button("asset-close", cx)),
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
                                ui::name_block(
                                    name.clone().unwrap_or_else(|| {
                                        r.text(
                                            "Select a file in the library",
                                            "在左侧资源库中选择文件",
                                        )
                                        .to_owned()
                                    }),
                                    15.,
                                    FG,
                                )
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .id("asset-filename")
                                .when_some(name.filter(|_| self.show_hints()), |v, title| {
                                    v.tooltip(ui::tooltip(title))
                                }),
                            )
                            .child(ui::name(target, 12., DIM)),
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
            .when_some(info, |v, info| {
                let md = info.metadata.as_ref();
                let db = |val: Option<f32>| {
                    val.map(|n| format!("{n:+.1}"))
                        .unwrap_or_else(|| "—".into())
                };
                let rate = info
                    .sample_rate
                    .map(|n| format!("{n:.0} Hz"))
                    .unwrap_or_else(|| "—".into());
                let tint = if mismatch { RED } else { MINT };
                let level = |title, value, unit: &str| {
                    row().gap_1().child(label(title, 12., DIM)).child(mono(
                        format!("{} {unit}", db(value)),
                        12.,
                        tint,
                    ))
                };
                let detail = row()
                    .gap_3()
                    .flex_wrap()
                    .child(mono(info.architecture.clone(), 12., tint))
                    .child(mono(rate, 12., tint))
                    .child(mono(info.kind(), 12., tint))
                    .child(level("IN", md.and_then(|m| m.input_level_dbu), "dBu"))
                    .child(level("OUT", md.and_then(|m| m.output_level_dbu), "dBu"))
                    .child(level("RMS", md.and_then(|m| m.loudness), "dBFS"));
                let description = format!("{}   {}", info.description(), r.tags());
                v.child(detail).child(
                    ui::name(description.clone(), 12., DIM)
                        .id("asset-description")
                        .when(self.show_hints(), |v| v.tooltip(ui::tooltip(description))),
                )
            })
            .child(
                row()
                    .gap_2()
                    .child(
                        label(hint, 12., if double || mismatch { GOLD } else { DIM })
                            .flex_1()
                            .min_w_0()
                            .truncate(),
                    )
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
                .child(
                    ui::name_block(name.into_owned(), 16., FG)
                        .font_weight(gpui::FontWeight::SEMIBOLD),
                )
                .when(r.browser.kind() == Some(Kind::Nam), |v| {
                    v.child(
                        row()
                            .gap_2()
                            .child(action_button(
                                "prev-preview",
                                ui::shortcut(r.text("Previous", "上一个"), "←"),
                                BLUE,
                                Action::StepModel(false),
                                !r.loading(),
                                cx,
                            ))
                            .child(action_button(
                                "next-preview",
                                ui::shortcut(r.text("Next", "下一个"), "→"),
                                BLUE,
                                Action::StepModel(true),
                                !r.loading(),
                                cx,
                            ))
                            .child(mono(
                                if r.loading() {
                                    r.text("Preparing…", "准备中…").into()
                                } else if let Some(t) = r.preview_trim {
                                    format!("{}  {t:.1} dB", r.text("Preview", "仅试听"))
                                } else {
                                    r.text("Original level", "原始电平").into()
                                },
                                12.,
                                MINT,
                            )),
                    )
                })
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
                                ui::shortcut(r.text("Unmute", "取消静音"), "M")
                            } else {
                                ui::shortcut(r.text("Mute", "静音"), "M")
                            },
                            RED,
                            Action::Mute,
                            cx,
                        ))
                        .child(div().flex_1())
                        .child(button(
                            "revert",
                            ui::shortcut(r.text("Revert", "恢复原音色"), "Esc"),
                            DIM,
                            Action::EndAudition(false),
                            cx,
                        ))
                        .child(button(
                            "keep",
                            ui::shortcut(r.text("Keep", "保留"), "Enter"),
                            GOLD,
                            Action::EndAudition(true),
                            cx,
                        )),
                ),
        )
    }
}
