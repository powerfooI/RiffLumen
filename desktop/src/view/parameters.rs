use super::overlays::Form;
use super::*;
use rifflumen_ui::{knob, MenuEvent};

impl Studio {
    pub(super) fn parameter_control(
        &self,
        kind: Kind,
        i: usize,
        current: i16,
        tint: u32,
        compact: bool,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        let spec = kind.parameters()[i];
        let choices = kind.choices(i);
        let saved = self
            .rig
            .selected
            .and_then(|slot| self.rig.saved_pedal(slot))
            .and_then(|p| p.values.get(i))
            .copied()
            .filter(|&v| v != current);
        let title = if saved.is_some() {
            format!("{} •", spec.name)
        } else {
            spec.name.to_owned()
        };
        let discrete = || {
            col()
                .min_w(px(if compact { 133. } else { 144. }))
                .px_2()
                .flex_1()
                .items_center()
                .justify_center()
                .gap_3()
                .child(strong(
                    title.clone(),
                    BODY,
                    if saved.is_some() { GOLD } else { FG },
                ))
        };
        if choices == ["Off", "On"] {
            return discrete()
                .child(ui::switch(
                    ("binary", i),
                    current != 0,
                    tint,
                    cx.listener(move |s, &checked: &bool, _, cx| {
                        s.apply(Action::SetValue(i, i16::from(checked)), cx)
                    }),
                ))
                .child(mono(choices[current as usize], BODY, tint))
                .into_any_element();
        }
        if !choices.is_empty() {
            return discrete()
                .child(
                    ui::dropdown(
                        ("choice", i),
                        choices,
                        current as usize,
                        self.overlays.choice == Some(overlays::Choice::Parameter(i)),
                        cx.listener(move |s, e: &MenuEvent, _, cx| {
                            match *e {
                                MenuEvent::Open => {
                                    s.overlays.choice = Some(overlays::Choice::Parameter(i))
                                }
                                MenuEvent::Close => s.overlays.choice = None,
                                MenuEvent::Select(v) => s.apply(Action::SetValue(i, v as i16), cx),
                            }
                            cx.notify();
                        }),
                    )
                    .when(compact, |s| s.gap_1().px_2())
                    .w_full(),
                )
                .into_any_element();
        }
        let value = if kind == Kind::Peq && spec.unit == "×0.1" {
            format!("{:.1}", f32::from(current) / 10.)
        } else if kind.off_value(i) == Some(current) {
            "OFF".to_owned()
        } else {
            format!("{current} {}", spec.unit)
        };
        let control = knob(("dial", i))
            .compact(compact)
            .label(title)
            .range(spec.min..=spec.max)
            .step(spec.step)
            .value(current)
            .default_value(spec.default)
            .display(value)
            .accent(tint);
        let control = if self.show_hints() {
            let tip=self.rig.text(
                "Turn the rim or drag the center vertically | Shift for fine control | Double-click to reset | Click value to type",
                "沿外圈旋转，或按住中心上下拖动。按住 Shift 微调，双击重置，点击数值输入",
            );
            if let Some(v) = saved {
                let unit = if kind == Kind::Peq && spec.unit == "×0.1" {
                    format!("{:.1}", v as f32 / 10.)
                } else {
                    format!("{v} {}", spec.unit)
                };
                control.hint(format!(
                    "{}  {unit}    ·    {tip}",
                    self.rig.text("Saved", "已保存")
                ))
            } else {
                control.hint(tip)
            }
        } else {
            control
        };
        control
            .on_edit(cx.listener(move |s, _, w, cx| s.open_prompt(Form::Value(i), w, cx)))
            .on_gesture(
                cx.listener(move |s, &active, _, cx| s.apply(Action::Gesture(i, active), cx)),
            )
            .on_change(cx.listener(move |s, &v, _, cx| s.apply(Action::SetValue(i, v), cx)))
            .into_any_element()
    }

    pub(super) fn inspector(&self, narrow: bool, cx: &mut Context<Self>) -> Div {
        let r = &self.rig;
        let Some(slot) = r.selected else {
            return col()
                .size_full()
                .justify_center()
                .items_center()
                .child(button(
                    "first",
                    Icon::Plus.before(r.text("Add effect", "添加效果器")),
                    GOLD,
                    Action::Add(0),
                    cx,
                ));
        };
        let Some(fx) = slot.pedal(r.session.board()) else {
            return col();
        };
        let (family, tint) = art::family(fx.kind);
        let controls = if fx.kind == Kind::Peq {
            self.peq_editor(slot, fx, cx).into_any_element()
        } else {
            let mut controls = row()
                .id(("knobs", slot.lane * 64 + slot.index))
                .overflow_x_scroll()
                .flex_1()
                .min_h_0()
                .px_3()
                .justify_center();
            let count = fx.kind.parameters().len();
            let compact = count >= 8 || narrow && (count >= 7 || fx.kind == Kind::Speaker);
            for (i, &value) in fx
                .values
                .iter()
                .take(fx.kind.parameters().len())
                .enumerate()
            {
                if (i == 3
                    && matches!(
                        fx.kind,
                        Kind::Brit2204
                            | Kind::Stack
                            | Kind::Concert
                            | Kind::Speaker
                            | Kind::DualDelay
                    ))
                    || (i == 6 && fx.kind == Kind::DualDelay)
                {
                    controls =
                        controls.child(div().h(px(64.)).w(px(1.)).bg(rgb(EDGE)).flex_shrink_0());
                }
                controls = controls.child(
                    row()
                        .justify_center()
                        .flex_1()
                        .max_w(px(188.))
                        .min_w(px(if !fx.kind.choices(i).is_empty() {
                            if compact {
                                133.
                            } else {
                                144.
                            }
                        } else if compact {
                            75.
                        } else {
                            105.
                        }))
                        .child(self.parameter_control(fx.kind, i, value, tint, compact, cx)),
                );
            }
            controls.into_any_element()
        };
        let locked = r.session.locks().replaces(fx.kind);
        let state = if locked {
            r.text("Global lock", "全局接管")
        } else if fx.enabled {
            r.text("Enabled", "已启用")
        } else {
            r.text("Bypassed", "已旁通")
        };
        let peq = fx.kind == Kind::Peq;
        let glow = if locked {
            BLUE
        } else if fx.enabled {
            tint
        } else {
            SOFT
        };
        col()
            .size_full()
            .child(
                row()
                    .px_4()
                    .gap_3()
                    .bg(rgb(RAIL))
                    .h(px(if peq { 44. } else { 48. }))
                    .flex_shrink_0()
                    .border_b_1()
                    .border_color(rgb(EDGE))
                    .child(
                        button(
                            "toggle",
                            Icon::Power.before(state),
                            glow,
                            Action::Toggle(slot),
                            cx,
                        )
                        .h(px(28.))
                        .px_2()
                        .bg(rgb(WELL))
                        .when(self.show_hints(), |v| {
                            v.tooltip(ui::shortcut_tooltip(
                                r.text("Toggle effect", "开关效果器"),
                                "Enter",
                            ))
                        }),
                    )
                    .child(div().w(px(1.)).h(px(16.)).bg(rgb(EDGE)))
                    .child(mono(
                        format!("{} {:02}", LANES[slot.lane], slot.index + 1),
                        11.,
                        DIM,
                    ))
                    .child(strong(fx.kind.name(), 16., FG))
                    .when(!peq && fx.capture.is_none(), |v| v.child(mono(family, 11., tint)))
                    .when(fx.capture.is_some(), |v| {
                        let adjusted = fx.pick_response || fx.values.iter().zip(fx.kind.parameters())
                            .any(|(value, spec)| *value != spec.default);
                        let (name, color) = if adjusted {
                            (r.text("Adjusted", "实采微调"), GOLD)
                        } else {
                            (r.text("Captured", "原始实采"), MINT)
                        };
                        v.child(row().id("capture-status").flex_shrink_0().px_2().h(px(22.))
                            .rounded_md().bg(rgb(WELL))
                            .child(label(name, 12., color))
                            .when(self.show_hints(), |v| v.tooltip(ui::tooltip(r.text(
                                "Knobs shape a single captured setting. Reset restores the measured tone.",
                                "只实采了一个旋钮组合。调节由软件模拟，点重置可恢复实采音色。",
                            )))))
                    })
                    .when_some(fx.display_file(), |v, path| {
                        let title = path
                            .file_name()
                            .unwrap_or_default()
                            .to_string_lossy()
                            .into_owned();
                        v.child(
                            button(
                                "swap-file",
                                ButtonLabel::Name(title.clone().into()),
                                tint,
                                Action::PickAsset(fx.kind, Some((slot, true))),
                                cx,
                            )
                            .max_w(px(150.))
                            .when(self.show_hints(), |v| v.tooltip(ui::tooltip(title)))
                            .h(px(26.)),
                        )
                    })
                    .when(!peq, |v| v.child(ui::grille()))
                    .when(fx.kind.supports_pick_response(), |v| {
                        let active = fx.pick_response;
                        v.child(
                            row()
                                .gap_2()
                                .child(label(
                                    r.text("Pick dynamics", "拨弦动态"),
                                    13.,
                                    if active { MINT } else { DIM },
                                ))
                                .child(
                                    ui::switch(
                                        "pick-response",
                                        active,
                                        MINT,
                                        cx.listener(move |s, &checked: &bool, _, cx| {
                                            s.apply(Action::PickResponse(slot, checked), cx)
                                        }),
                                    )
                                    .when(
                                        self.show_hints(),
                                        |s| {
                                            s.tooltip(ui::tooltip(r.text(
                                "Light picking drives this pedal less. Shared by all scenes.",
                                "轻拨时减小这个单块的失真，所有场景共用。",
                            )))
                                        },
                                    ),
                                ),
                        )
                    })
                    .when(fx.kind == Kind::Peq, |v| {
                        v.gap_2()
                            .px_3()
                            .child(mono("IN", 11., BLUE))
                            .child(mono("OUT", 11., MINT))
                            .child(
                                button(
                                    "hold",
                                    r.text("Hold", "保持"),
                                    if r.analyzer.hold { LILAC } else { DIM },
                                    Action::HoldPeaks,
                                    cx,
                                )
                                .h(px(26.))
                                .px_2(),
                            )
                            .child(
                                action_button(
                                    "band-listen",
                                    r.text("Solo", "独听"),
                                    if r.analyzer.solo { GOLD } else { DIM },
                                    Action::ListenBand,
                                    r.session.is_monitoring()
                                        && r.band < 4
                                        && !r.session.bypassed(),
                                    cx,
                                )
                                .h(px(26.))
                                .px_2(),
                            )
                    })
                    .when(peq, |v| v.child(div().flex_1()))
                    .when(r.pedal_changed(slot),|v|v.child(button(
                        "restore-pedal", if narrow || peq || fx.capture.is_some(){Icon::Undo.into()}else{Icon::Undo.before(r.text("Revert","还原"))}, GOLD,Action::RestorePedal(slot),cx
                    ).h(px(27.)).px_2().bg(rgb(WARM)).tooltip(ui::tooltip(r.text(
                        "Restore this slot’s saved settings and bypass state. Undo with ⌘Z.",
                        "还原此位置已保存的参数与开关状态，可按 ⌘Z 撤销。")))))
                    .child(
                        ui::button(
                            "actions",
                            Icon::More,
                            DIM,
                            true,
                            cx.listener(move |s, e: &gpui::ClickEvent, _, cx| {
                                s.effect_menu(slot, e.position(), cx)
                            }),
                        )
                        .bg(gpui::transparent_black())
                        .when(self.show_hints(), |s| {
                            s.tooltip(ui::tooltip(
                                r.text("Effect actions", "效果器操作"),
                            ))
                        }),
                    ),
            )
            .child(controls)
    }
}
