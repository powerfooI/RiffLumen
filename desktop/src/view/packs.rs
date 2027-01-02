//! Pack browser and non-destructive preview controls.
use super::*;
use crate::rig::{Instrument, PackCommand as Pack, PreviewCommand as P, Style, Tags};
use gpui::PathPromptOptions;
use Action::{Packs, Preview};

impl Studio {
    fn choose_pack(&mut self, cx: &mut Context<Self>) {
        let paths = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some(self.rig.text("Import ZIP", "导入 ZIP").into()),
        });
        cx.spawn(async move |this, cx| {
            let Ok(result) = paths.await else { return };
            let _ = this.update(cx, |s, cx| match result {
                Ok(Some(paths)) if s.rig.page == Page::Packs => {
                    if let Some(path) = paths.into_iter().next() {
                        if let Err(e) = s.rig.import_pack(path) {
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

    fn instrument_title(&self, i: Instrument) -> &'static str {
        let r = &self.rig;
        match i {
            Instrument::Electric => r.text("Electric", "电吉他"),
            Instrument::Acoustic => r.text("Acoustic", "木吉他"),
            Instrument::Bass => r.text("Bass", "贝斯"),
        }
    }

    fn style_title(&self, s: Style) -> &'static str {
        let r = &self.rig;
        match s {
            Style::Clean => r.text("Clean", "清音"),
            Style::Drive => r.text("Drive", "过载"),
            Style::Lead => r.text("Lead", "主音"),
            Style::Heavy => r.text("Heavy", "重型"),
            Style::Ambient => r.text("Ambient", "氛围"),
        }
    }

    pub(super) fn tone_tags(&self, tags: &Tags) -> String {
        format!(
            "{}   {}",
            self.instrument_title(tags.instrument),
            self.style_title(tags.style)
        )
    }

    fn pack_filters(&self, cx: &mut Context<Self>) -> Div {
        let r = &self.rig;
        let p = &r.packs;
        let group = |title| row().gap_1().child(label(title, 13., DIM).w(px(84.)));
        let all = r.text("All", "全部");
        let mut instruments = group(r.text("Instrument", "乐器"));
        let mut styles = group(r.text("Style", "风格"));
        let active = |v: Stateful<Div>, on| v.h(px(27.)).when(on, |v| v.bg(rgb(WARM)));
        for (i, value) in [
            None,
            Some(Instrument::Electric),
            Some(Instrument::Acoustic),
            Some(Instrument::Bass),
        ]
        .into_iter()
        .enumerate()
        {
            let on = p.instrument == value;
            instruments = instruments.child(active(
                button(
                    ("pack-instrument", i),
                    value.map_or(all, |v| self.instrument_title(v)),
                    if on { GOLD } else { DIM },
                    Packs(Pack::Instrument(value)),
                    cx,
                ),
                on,
            ));
        }
        for (i, value) in [
            None,
            Some(Style::Clean),
            Some(Style::Drive),
            Some(Style::Lead),
            Some(Style::Heavy),
            Some(Style::Ambient),
        ]
        .into_iter()
        .enumerate()
        {
            let on = p.style == value;
            styles = styles.child(active(
                button(
                    ("pack-style", i),
                    value.map_or(all, |v| self.style_title(v)),
                    if on { GOLD } else { DIM },
                    Packs(Pack::Style(value)),
                    cx,
                ),
                on,
            ));
        }
        col()
            .gap_2()
            .flex_shrink_0()
            .child(instruments)
            .child(styles)
    }

    pub(super) fn pack_page(&self, short: bool, cx: &mut Context<Self>) -> Div {
        let r = &self.rig;
        let p = &r.packs;
        let writable = r.studio_writable() && !r.loading();
        let header = row()
            .gap_3()
            .child(ui::heading(
                Icon::Folder,
                r.text("Preset packs", "音色包"),
                GOLD,
            ))
            .child(
                label(
                    if !r.studio_writable() {
                        r.text("Read only", "只读")
                    } else if r.loading() {
                        r.text("Checking ZIP…", "正在检查 ZIP…")
                    } else {
                        r.text(
                            "Import a ZIP with native presets. Import it again to update.",
                            "导入 RiffLumen 预设 ZIP。再次导入同名包即可更新。",
                        )
                    },
                    13.,
                    DIM,
                )
                .truncate()
                .flex_1(),
            )
            .when(p.pending.is_none(), |v| {
                v.child(
                    ui::button(
                        "import-pack",
                        Icon::Plus.before(r.text("Import ZIP…", "导入 ZIP…")),
                        BG,
                        writable,
                        cx.listener(|s, _, _, cx| s.choose_pack(cx)),
                    )
                    .when(writable, |b| b.bg(rgb(GOLD))),
                )
            })
            .child(self.toolbar_button(
                "close-packs",
                Icon::Close,
                Action::Browse(Tab::Local),
                r.text("Close packs", "关闭音色包"),
                None,
                cx,
            ));
        let page = col()
            .mx_5()
            .mb_4()
            .flex_1()
            .min_h_0()
            .gap(px(if short { 10. } else { 16. }))
            .child(header);
        if let Some(pending) = &p.pending {
            let remove = pending.removing();
            let previous = pending.previous.as_ref();
            let title = if remove {
                r.text("Uninstall pack", "卸载音色包")
            } else if previous.is_some() {
                r.text("Update pack", "更新音色包")
            } else {
                r.text("Install pack", "安装音色包")
            };
            let count = pending.pack.tones.len();
            let numbers = match previous.filter(|_| !remove) {
                Some(old) => format!("{} → {count}", old.tones.len()),
                None => count.to_string(),
            };
            let tone = if remove { RED } else { GOLD };
            let detail = if previous.is_some() {
                r.text(
                    "The old folder will move to Pack Backups. Personal copies stay in your library.",
                    "原文件夹会移至资源库的 Pack Backups 目录，个人副本不受影响。",
                )
            } else {
                r.text(
                    "Save a copy to edit a read-only preset. MIDI assignments stay unchanged.",
                    "包内预设为只读，修改后可保存副本。现有 MIDI 编号保持不变。",
                )
            };
            let info = row()
                .gap_3()
                .child(ui::name(pending.pack.name.clone(), 18., FG).flex_1())
                .child(mono(
                    format!("{numbers} {}", r.text("presets", "个预设")),
                    14.,
                    SILVER,
                ));
            let buttons = row()
                .justify_end()
                .gap_2()
                .child(button(
                    "cancel-pack",
                    r.text("Cancel", "取消"),
                    SILVER,
                    Packs(Pack::Cancel),
                    cx,
                ))
                .child(
                    action_button("commit-pack", title, BG, Packs(Pack::Confirm), writable, cx)
                        .when(writable, |v| v.bg(rgb(tone))),
                );
            return page.child(
                col()
                    .bg(rgb(SURFACE))
                    .rounded_xl()
                    .p_5()
                    .gap_3()
                    .child(strong(title, 16., tone))
                    .child(info)
                    .child(label(detail, 13., DIM))
                    .child(buttons),
            );
        }
        if p.list.is_empty() {
            let title = if r.browser.scanning() {
                r.text("Scanning…", "正在扫描…")
            } else {
                r.text("No packs installed", "还没有安装音色包")
            };
            let detail = r.text(
                "Choose a ZIP with RiffLumen JSON presets in one folder or at the root.",
                "选择 ZIP 文件，将 RiffLumen 的 JSON 预设放在同一文件夹或压缩包根目录。",
            );
            let hint = r.text(
                "Use the play button next to any preset to preview it.",
                "点击预设旁的播放按钮，就能保留当前编辑并试听。",
            );
            return page.child(
                col()
                    .flex_1()
                    .items_center()
                    .justify_center()
                    .rounded_xl()
                    .bg(rgb(SURFACE))
                    .gap_3()
                    .child(Icon::Library.draw(GOLD))
                    .child(strong(title, 18., FG))
                    .child(label(detail, 14., DIM))
                    .child(label(hint, 13., DIM)),
            );
        }
        let mut list = col()
            .id("installed-packs")
            .gap_1()
            .overflow_y_scroll()
            .flex_1()
            .min_h_0();
        for (i, pack) in p.list.iter().enumerate() {
            let selected = p.selected.as_ref() == Some(&pack.name);
            list = list.child(
                row()
                    .id(("installed-pack", i))
                    .rounded_lg()
                    .bg(rgb(SURFACE))
                    .border_1()
                    .border_color(rgb(if selected { GOLD } else { EDGE }))
                    .gap_3()
                    .px_4()
                    .h(px(if short { 50. } else { 60. }))
                    .flex_shrink_0()
                    .cursor_pointer()
                    .hover(|v| v.bg(rgb(TILE)))
                    .child(Icon::Folder.draw(if selected { GOLD } else { DIM }))
                    .child(
                        ui::name(pack.name.clone(), 15., FG)
                            .flex_1()
                            .font_weight(gpui::FontWeight::SEMIBOLD),
                    )
                    .child(mono(
                        format!("{} {}", pack.tones.len(), r.text("presets", "个预设")),
                        13.,
                        SILVER,
                    ))
                    .child(button(
                        ("select-pack", i),
                        if selected {
                            r.text("Selected", "已选中")
                        } else {
                            r.text("Browse", "浏览")
                        },
                        if selected { GOLD } else { BLUE },
                        Packs(Pack::Select(Some(i))),
                        cx,
                    ))
                    .child(action_button(
                        ("remove-pack", i),
                        r.text("Uninstall…", "卸载…"),
                        RED,
                        Packs(Pack::Remove(i)),
                        writable,
                        cx,
                    ))
                    .on_click(
                        cx.listener(move |s, _, _, cx| s.apply(Packs(Pack::Select(Some(i))), cx)),
                    ),
            );
        }
        page.child(
            row()
                .gap_2()
                .child(strong(r.text("Installed", "已安装"), 14., FG))
                .child(mono(p.list.len().to_string(), 13., DIM))
                .child(div().flex_1())
                .child(
                    button(
                        "all-packs",
                        r.text("All packs", "全部音色包"),
                        if p.selected.is_none() { GOLD } else { DIM },
                        Packs(Pack::Select(None)),
                        cx,
                    )
                    .h(px(26.)),
                ),
        )
        .child(list)
        .child(
            row()
                .gap_2()
                .child(Icon::Sliders.draw(DIM))
                .child(strong(r.text("Filter presets", "筛选音色"), 14., FG))
                .child(label(
                    r.text(
                        "Auto-tagged by name and effects",
                        "根据名称与效果器自动分类",
                    ),
                    12.,
                    SOFT,
                ))
                .child(div().flex_1())
                .child(mono(
                    format!("{} {}", r.entries.len(), r.text("matches", "个匹配")),
                    13.,
                    MINT,
                )),
        )
        .child(self.pack_filters(cx))
        .child(self.pack_preview(short, cx))
    }

    fn preview_transport(&self, cx: &mut Context<Self>) -> Div {
        let r = &self.rig;
        let playing = r.preview.playing();
        let ready = r.preview.ready.as_ref();

        row()
            .gap_1()
            .child(
                action_button(
                    "preview-prev",
                    Icon::Left,
                    FG,
                    Preview(P::Step(false)),
                    r.entries.len() > 1,
                    cx,
                )
                .tooltip(ui::shortcut_tooltip(r.text("Previous", "上一个"), "←")),
            )
            .child(
                action_button(
                    "preview-play",
                    if playing { Icon::Stop } else { Icon::Play },
                    MINT,
                    Preview(P::Toggle),
                    ready.is_some(),
                    cx,
                )
                .tooltip(ui::tooltip(if playing {
                    r.text("Stop preview", "停止试听")
                } else {
                    r.text("Loop preview", "循环试听")
                })),
            )
            .child(
                action_button(
                    "preview-next",
                    Icon::Right,
                    FG,
                    Preview(P::Step(true)),
                    r.entries.len() > 1,
                    cx,
                )
                .tooltip(ui::shortcut_tooltip(r.text("Next", "下一个"), "→")),
            )
            .child(
                action_button(
                    "preview-switch",
                    "A/B",
                    GOLD,
                    Preview(P::Switch),
                    ready.is_some_and(|c| c.audio.count() == 2),
                    cx,
                )
                .tooltip(ui::shortcut_tooltip(
                    r.text("Switch A/B", "切换 A/B"),
                    "Tab",
                )),
            )
    }

    fn pack_preview(&self, short: bool, cx: &mut Context<Self>) -> Div {
        let r = &self.rig;
        let v = &r.preview;
        let base = col()
            .rounded_xl()
            .bg(rgb(SURFACE))
            .p_3()
            .gap_2()
            .flex_shrink_0();
        let title = row().gap_2().child(Icon::Wave.draw(MINT)).child(strong(
            r.text("Preview", "音色试听"),
            15.,
            MINT,
        ));
        let Some(c) = &v.ready else {
            if v.entry.is_some() {
                return base
                    .child(title.child(div().flex_1()).child(self.toolbar_button(
                        "cancel-preview",
                        Icon::Close,
                        Preview(P::Close),
                        r.text("Cancel preview", "取消试听"),
                        Some("Esc"),
                        cx,
                    )))
                    .child(label(
                        r.text("Rendering preview…", "正在渲染试听音频…"),
                        13.,
                        SILVER,
                    ));
            }
            let detail = r.text(
                "Select a preset to compare. Play loops the same dry signal at matched loudness.",
                "点左侧音色名称准备对比，点播放按钮即可循环试听同一段干声，响度自动匹配。",
            );
            let hint = r.text(
                "Your edits stay on the board.",
                "当前效果链和未保存的编辑会保留。",
            );
            return base.child(title).child(label(detail, 13., SILVER)).when(
                !r.entries.is_empty(),
                |b| {
                    b.child(
                        row()
                            .gap_3()
                            .child(action_button(
                                "preview-first",
                                Icon::Play.before(r.text("Preview first", "试听第一个")),
                                MINT,
                                Preview(P::Play(0)),
                                r.preview_allowed(),
                                cx,
                            ))
                            .child(label(hint, 13., DIM)),
                    )
                },
            );
        };
        let pair = c.audio.count() == 2;
        let source = if c.take {
            r.text("Dry take", "干声录音")
        } else {
            r.text("Reference plucks", "内置拨弦")
        };
        let seconds = c.audio.frames() as f32 / c.audio.rate() as f32;
        let meta = row()
            .gap_3()
            .child(mono(source, 12., DIM))
            .child(mono(format!("{seconds:.1} s"), 12., DIM))
            .child(mono(format!("{:.1} LUFS", c.audio.lufs()), 12., DIM));
        let mut waves = row().gap_3();
        for (i, peaks) in c.waveforms.iter().enumerate() {
            let a = pair && i == 0;
            let selected = v.side_a == a;
            let accent = if a { GOLD } else { MINT };
            let name = if a { &c.a } else { &c.b.name };
            waves = waves.child(
                col()
                    .id(("preview-side", i))
                    .flex_1()
                    .min_w_0()
                    .rounded_lg()
                    .border_1()
                    .border_color(rgb(if selected { accent } else { EDGE }))
                    .bg(rgb(WELL))
                    .px_3()
                    .py_1()
                    .when(!selected, |w| {
                        w.cursor_pointer()
                            .hover(|w| w.bg(rgb(TILE)))
                            .on_click(cx.listener(|s, _, _, cx| s.apply(Preview(P::Switch), cx)))
                    })
                    .child(
                        row()
                            .gap_2()
                            .child(mono(if a { "A" } else { "B" }, 14., accent))
                            .child(
                                ui::name(name.clone(), 14., if selected { FG } else { DIM })
                                    .flex_1(),
                            ),
                    )
                    .child(ui::waveform(peaks.clone(), v.position(), accent)),
            );
        }
        let effects =
            c.b.pedals()
                .filter(|p| p.enabled)
                .map(|p| p.kind.name())
                .collect::<Vec<_>>();
        let i = r.preview_index();
        let pinned = v.pinned.as_ref() == Some(&c.b);
        let starred = v
            .entry
            .as_ref()
            .is_some_and(|e| r.shelf.favorites().contains(e));
        base.child(
            title
                .child(div().flex_1())
                .child(meta)
                .child(self.toolbar_button(
                    "close-preview",
                    Icon::Close,
                    Preview(P::Close),
                    r.text("Close preview", "关闭试听"),
                    Some("Esc"),
                    cx,
                )),
        )
        .child(waves)
        .when(!short && !effects.is_empty(), |w| {
            w.child(
                row().gap_2().child(mono("B", 12., MINT)).child(
                    label(effects.join(r.text(", ", "、")), 12., DIM)
                        .truncate()
                        .flex_1(),
                ),
            )
        })
        .child(
            row()
                .gap_2()
                .child(self.preview_transport(cx))
                .child(action_button(
                    "preview-pin",
                    if pinned {
                        r.text("Pinned for next A", "已设为下次 A")
                    } else {
                        r.text("Use B as next A", "将 B 设为下次 A")
                    },
                    GOLD,
                    Preview(P::Pin),
                    !pinned,
                    cx,
                ))
                .child(div().flex_1())
                .child(
                    action_button(
                        "star-preview",
                        Icon::Star { filled: starred },
                        if starred { GOLD } else { DIM },
                        Action::Star(i.unwrap_or(0)),
                        i.is_some(),
                        cx,
                    )
                    .tooltip(ui::tooltip(r.text("Favorite B", "收藏 B"))),
                )
                .child(
                    action_button(
                        "load-preview",
                        r.text("Load B", "载入 B"),
                        BG,
                        Action::Open(i.unwrap_or(0)),
                        i.is_some(),
                        cx,
                    )
                    .when(i.is_some(), |b| b.bg(rgb(MINT))),
                ),
        )
    }

    pub(super) fn preview_dock(&self, cx: &mut Context<Self>) -> Div {
        let r = &self.rig;
        let v = &r.preview;
        let name = match &v.ready {
            Some(c) if v.side_a => format!("A   {}", c.a),
            Some(c) => format!("B   {}", c.b.name),
            None => r.text("Rendering…", "正在渲染…").to_owned(),
        };
        col()
            .gap_1()
            .border_t_1()
            .border_color(rgb(LINE))
            .px_3()
            .py_2()
            .flex_shrink_0()
            .child(
                row()
                    .gap_1()
                    .child(ui::name(name, 13., MINT).flex_1())
                    .child(self.toolbar_button(
                        "close-preview",
                        Icon::Close,
                        Preview(P::Close),
                        r.text("Close preview", "关闭试听"),
                        Some("Esc"),
                        cx,
                    )),
            )
            .child(self.preview_transport(cx))
    }
}
