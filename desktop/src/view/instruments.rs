//! The live input settings, the selected profile and its recall policy are
//! separate. Inspecting a different guitar never changes what is heard.
use super::{overlays::Form, *};
use crate::rig::InstrumentEdit;
use rifflumen::{
    dsp::locks::{Lock, Locks, COMPENSATION_HZ, COMPENSATION_LIMIT},
    session::{InstrumentTone, MAX_INSTRUMENTS},
};

impl Studio {
    fn instrument_button(
        &self,
        id: &'static str,
        title: impl Into<ButtonLabel>,
        edit: InstrumentEdit,
        tint: u32,
        available: bool,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        ui::button(
            id,
            title,
            tint,
            available && !self.rig.loading(),
            cx.listener(move |s, _, w, cx| s.open_prompt(Form::Instrument(edit), w, cx)),
        )
        .px_2()
        .h(px(28.))
    }

    fn lock_summary(&self, locks: Locks) -> Div {
        let r = &self.rig;
        let trim = locks
            .get(Lock::Input)
            .map_or(r.session.board().input_db, |v| v[0]);
        let mut summary = row().gap_3().min_w_0().overflow_hidden().child(mono(
            format!("IN {trim:+} dB"),
            12.,
            MINT,
        ));
        for (key, name, unit, color) in [
            (Lock::Gate, r.text("Gate", "门限"), "dB", BLUE),
            (Lock::Transpose, r.text("Shift", "移调"), "st", GOLD),
            (Lock::Doubler, r.text("Width", "双轨"), "ms", LILAC),
        ] {
            if let Some([value, ..]) = locks.get(key) {
                summary = summary.child(mono(format!("{name} {value} {unit}"), 12., color));
            }
        }
        summary
    }

    fn compensation(&self, short: bool, cx: &mut Context<Self>) -> Div {
        let r = &self.rig;
        let bank = &r.shelf.instruments;
        let locks = r.session.locks();
        let gains = locks.compensation();
        let mut bands = row().gap(px(if short { 16. } else { 24. }));
        for (i, hz) in COMPENSATION_HZ.into_iter().enumerate() {
            let label = if hz >= 1000 {
                format!("{} kHz", f32::from(hz) / 1000.)
            } else {
                format!("{hz} Hz")
            };
            bands =
                bands.child(
                    col().flex_1().min_w_0().child(
                        ui::slider(("instrument-eq", i))
                            .label(label)
                            .range(-COMPENSATION_LIMIT..=COMPENSATION_LIMIT)
                            .value(gains[i])
                            .default_value(0)
                            .display(format!("{:+} dB", gains[i]))
                            .accent([MINT, BLUE, LILAC, GOLD][i])
                            .disabled(r.loading())
                            .on_change(cx.listener(move |s, &v, _, cx| {
                                s.apply(Action::Compensation(i, v), cx)
                            })),
                    ),
                );
        }
        let mut head = row().gap_2().child(ui::heading(
            Icon::Sliders,
            r.text("Input EQ", "输入补偿 EQ"),
            GOLD,
        ));
        if let Some(i) = bank.selected() {
            head = head
                .child(
                    ui::name(bank.entries()[i].name.clone(), 13., FG)
                        .id("eq-instrument")
                        .tooltip(ui::tooltip(bank.entries()[i].name.clone())),
                )
                .when(bank.active(&r.session).is_none(), |v| {
                    v.child(label(r.text("Edited", "已调整"), 12., GOLD))
                });
        }
        ui::panel()
            .flex_shrink_0()
            .px_4()
            .py_3()
            .gap(px(if short { 6. } else { 10. }))
            .child(
                head.child(div().flex_1())
                    .child(
                        action_button(
                            "eq-flat",
                            r.text("Flat", "归零"),
                            DIM,
                            Action::FlatCompensation,
                            gains != [0; 4] && !r.loading(),
                            cx,
                        )
                        .px_2()
                        .h(px(28.)),
                    )
                    .child(
                        button(
                            "measure-instrument",
                            ui::shortcut(r.text("Calibrate", "电平校准"), "F9"),
                            BLUE,
                            Action::Diagnostics,
                            cx,
                        )
                        .px_2()
                        .h(px(28.)),
                    )
                    .child(
                        self.instrument_button(
                            "add-instrument",
                            Icon::Plus.before(r.text("Save new", "保存新档案")),
                            InstrumentEdit::Save,
                            GOLD,
                            bank.entries().len() < MAX_INSTRUMENTS,
                            cx,
                        )
                        .bg(rgb(WARM)),
                    ),
            )
            .child(bands)
            .child(
                row()
                    .gap_3()
                    .child(self.lock_summary(locks))
                    .child(div().flex_1())
                    .child(label(
                        r.text(
                            "Before effects. Double-click to reset.",
                            "效果链前生效，双击恢复默认值",
                        ),
                        12.,
                        DIM,
                    )),
            )
    }

    fn instrument_detail(&self, i: usize, short: bool, cx: &mut Context<Self>) -> Div {
        use InstrumentEdit::*;
        use InstrumentTone::*;
        let r = &self.rig;
        let bank = &r.shelf.instruments;
        let profile = &bank.entries()[i];
        let mut policy = ui::segments().min_w_0().flex_1();
        for (mode, name, ready) in [
            (Keep, r.text("Keep tone", "保留音色"), true),
            (
                Preset,
                r.text("Preset", "默认预设"),
                profile.preset.is_some(),
            ),
            (Chain, r.text("My chain", "专属链"), profile.chain.is_some()),
        ] {
            let on = profile.tone == mode;
            policy = policy.child(
                action_button(
                    ("recall-policy", mode as usize),
                    name,
                    if on { GOLD } else { DIM },
                    Action::InstrumentTone(i, mode),
                    ready && !r.loading(),
                    cx,
                )
                .flex_1()
                .h(px(26.))
                .px_1()
                .bg(rgb(if on { EDGE } else { WELL })),
            );
        }
        let linked = profile.preset.as_ref().map(|e| match e {
            Entry::Factory(n) => FACTORY[*n].to_owned(),
            Entry::File(p) => p
                .file_stem()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned(),
        });
        let snapshot = profile
            .chain
            .as_ref()
            .map(|p| format!("{}  |  {} FX", p.name, p.pedals().count()));
        let mut detail = ui::panel()
            .flex_1()
            .min_w_0()
            .h_full()
            .justify_between()
            .p(px(if short { 12. } else { 16. }))
            .child(
                row()
                    .gap_2()
                    .child(
                        ui::name_block(profile.name.clone(), 15., FG)
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .flex_1()
                            .id("instrument-title")
                            .tooltip(ui::tooltip(profile.name.clone())),
                    )
                    .child(self.instrument_button(
                        "update-instrument",
                        r.text("Update input & EQ", "更新输入与 EQ"),
                        Update(i),
                        GOLD,
                        bank.active(&r.session) != Some(i),
                        cx,
                    ))
                    .child(self.instrument_button(
                        "rename-instrument",
                        r.text("Rename", "重命名"),
                        Rename(i),
                        DIM,
                        true,
                        cx,
                    ))
                    .child(self.instrument_button(
                        "delete-instrument",
                        r.text("Delete", "删除"),
                        Remove(i),
                        RED,
                        true,
                        cx,
                    )),
            )
            .child(self.lock_summary(profile.locks))
            .child(
                row().gap_3().child(mono("EQ", 11., DIM)).children(
                    profile
                        .locks
                        .compensation()
                        .into_iter()
                        .enumerate()
                        .map(|(n, g)| mono(format!("{g:+} dB"), 12., [MINT, BLUE, LILAC, GOLD][n])),
                ),
            )
            .child(
                row()
                    .gap_2()
                    .child(label(r.text("On recall", "调用时"), 12., DIM))
                    .child(policy),
            )
            .child(self.tone_context(r.text("Current tone", "当前音色")));
        for (name, value, icon, set, unset, btn, available, tint) in [
            (
                r.text("Default preset", "默认预设"),
                linked,
                Icon::Library,
                Bind(i),
                Unbind(i),
                r.text("Link current", "绑定当前预设"),
                r.session.source().is_some(),
                BLUE,
            ),
            (
                r.text("Private chain", "专属效果器链"),
                snapshot,
                Icon::Double,
                CaptureChain(i),
                ClearChain(i),
                r.text("Save chain", "保存当前链"),
                true,
                LILAC,
            ),
        ] {
            let filled = value.is_some();
            let unset_tip = if matches!(unset, Unbind(_)) {
                r.text("Unlink preset", "解除绑定")
            } else {
                r.text("Delete snapshot", "删除专属链")
            };
            let (pick, remove) = if matches!(set, Bind(_)) {
                ("bind-preset", "unlink-preset")
            } else {
                ("save-chain", "clear-chain")
            };
            let title = value.unwrap_or_else(|| r.text("None", "未设置").into());
            detail = detail.child(
                row()
                    .gap_2()
                    .px_2()
                    .py_1()
                    .bg(rgb(WELL))
                    .rounded_md()
                    .child(icon.draw(tint))
                    .child(label(name, 12., DIM).w(px(82.)).flex_shrink_0())
                    .child(
                        ui::name(title.clone(), 13., if filled { FG } else { SOFT })
                            .flex_1()
                            .id((pick, 0usize))
                            .tooltip(ui::tooltip(title)),
                    )
                    .child(
                        self.instrument_button(pick, btn, set, tint, available, cx)
                            .w(px(108.))
                            .px_1(),
                    )
                    .when(!filled, |v| v.child(div().w(px(24.)).flex_shrink_0()))
                    .when(filled, |v| {
                        v.child(
                            self.instrument_button(remove, Icon::Close, unset, DIM, true, cx)
                                .size(px(24.))
                                .bg(rgb(WELL))
                                .tooltip(ui::tooltip(unset_tip)),
                        )
                    }),
            );
        }
        detail.child(
            label(
                if r.session.source().is_none() {
                    r.text(
                        "Select a saved preset in the library to link it.",
                        "请在左侧资源库选择已保存的预设再绑定。",
                    )
                } else {
                    r.text(
                        "A link follows saved edits. A chain keeps a separate copy.",
                        "绑定跟随预设更新，专属链独立保存当前编辑。",
                    )
                },
                12.,
                DIM,
            )
            .truncate(),
        )
    }

    pub(super) fn instrument_page(&self, short: bool, cx: &mut Context<Self>) -> Div {
        let r = &self.rig;
        let bank = &r.shelf.instruments;
        let n = bank.entries().len();
        let mut body = col()
            .flex_1()
            .min_h_0()
            .gap_3()
            .child(self.compensation(short, cx));
        let Some(focus) = r.inspected_instrument() else {
            return body.child(ui::panel().flex_1().items_center().justify_center().gap_3()
                .child(ui::emblem(Icon::Input,MINT))
                .child(strong(r.text("Set up your first instrument","添加第一把琴"),19.,FG))
                .child(label(r.text("Adjust input and EQ, save a profile, then link a preset or save a private chain.",
                    "调整输入和补偿 EQ，保存新档案后即可绑定默认预设或保存专属效果器链。"),13.,DIM)));
        };
        let mut list = col()
            .id("instrument-list")
            .overflow_y_scroll()
            .min_h_0()
            .flex_1()
            .gap_1();
        for (i, entry) in bank.entries().iter().enumerate() {
            let active = bank.active(&r.session) == Some(i);
            let mode = match entry.tone {
                InstrumentTone::Keep => r.text("Keep tone", "保留音色"),
                InstrumentTone::Preset => r.text("Preset", "默认预设"),
                InstrumentTone::Chain => r.text("My chain", "专属链"),
            };
            list = list.child(
                row()
                    .id(("profile", i))
                    .tooltip(ui::tooltip(entry.name.clone()))
                    .flex_shrink_0()
                    .cursor_pointer()
                    .px_2()
                    .gap_2()
                    .h(px(if short { 62. } else { 68. }))
                    .rounded_md()
                    .bg(rgb(if i == focus { RAISED } else { WELL }))
                    .border_1()
                    .border_color(rgb(if i == focus { WIRE } else { WELL }))
                    .hover(|v| v.bg(rgb(TILE)))
                    .child(
                        col()
                            .gap_1()
                            .min_w_0()
                            .flex_1()
                            .child(
                                ui::name_block(
                                    entry.name.clone(),
                                    13.,
                                    if active { MINT } else { FG },
                                )
                                .font_weight(gpui::FontWeight::SEMIBOLD),
                            )
                            .child(
                                row()
                                    .gap_2()
                                    .child(label(mode, 11., DIM))
                                    .when(active, |v| {
                                        v.child(status_label(r.text("Active", "使用中"), MINT))
                                    }),
                            ),
                    )
                    .child(
                        action_button(
                            ("load-instrument", i),
                            r.text("Load", "调用"),
                            MINT,
                            Action::LoadInstrument(i),
                            !r.loading() && !(active && entry.tone == InstrumentTone::Keep),
                            cx,
                        )
                        .h(px(28.))
                        .px_2(),
                    )
                    .on_click(
                        cx.listener(move |s, _, _, cx| s.apply(Action::InspectInstrument(i), cx)),
                    ),
            );
        }
        body = body.child(
            row()
                .flex_1()
                .min_h_0()
                .gap_3()
                .child(
                    ui::panel()
                        .w(px(if short { 236. } else { 260. }))
                        .flex_shrink_0()
                        .h_full()
                        .p_2()
                        .gap_2()
                        .child(
                            row()
                                .px_1()
                                .justify_between()
                                .child(ui::heading(
                                    Icon::Input,
                                    r.text("Instruments", "乐器档案"),
                                    MINT,
                                ))
                                .child(mono(format!("{n:02} / {MAX_INSTRUMENTS}"), 11., SOFT)),
                        )
                        .child(list),
                )
                .child(self.instrument_detail(focus, short, cx)),
        );
        body
    }
}
