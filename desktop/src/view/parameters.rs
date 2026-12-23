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
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        let spec = kind.parameters()[i];
        let choices = kind.choices(i);
        let discrete = || {
            col()
                .min_w(px(144.))
                .px_2()
                .flex_1()
                .items_center()
                .justify_center()
                .gap_3()
                .child(strong(spec.name, BODY, FG))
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
            .label(spec.name)
            .range(spec.min..=spec.max)
            .step(spec.step)
            .value(current)
            .default_value(spec.default)
            .display(value)
            .accent(tint);
        let control = if self.show_hints() {
            control.hint(self.rig.text(
                "Drag vertically · Double-click to reset · Click the value to type",
                "上下拖动调节 · 双击重置 · 点击数值输入",
            ))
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

    pub(super) fn inspector(&self, cx: &mut Context<Self>) -> Div {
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
                .justify_start();
            for (i, &value) in fx
                .values
                .iter()
                .take(fx.kind.parameters().len())
                .enumerate()
            {
                controls = controls.child(self.parameter_control(fx.kind, i, value, tint, cx));
            }
            controls.into_any_element()
        };
        let state = if r.session.locks().replaces(fx.kind) {
            Icon::Ring.before(r.text("Global lock", "全局接管"))
        } else if fx.enabled {
            Icon::Dot.before(r.text("Enabled", "已启用"))
        } else {
            Icon::Ring.before(r.text("Bypassed", "已旁通"))
        };
        col()
            .size_full()
            .child(
                row()
                    .px_5()
                    .gap_3()
                    .h(px(if fx.kind == Kind::Peq { 44. } else { 54. }))
                    .flex_shrink_0()
                    .border_b_1()
                    .border_color(rgb(EDGE))
                    .child(mono(
                        format!("{}  {:02}", LANES[slot.lane], slot.index + 1),
                        12.,
                        SOFT,
                    ))
                    .child(strong(fx.kind.name(), 17., FG))
                    .when(fx.kind != Kind::Peq, |v| v.child(mono(family, 11., tint)))
                    .when_some(fx.file.as_ref(), |v, path| {
                        v.child(
                            button(
                                "swap-file",
                                path.file_name()
                                    .unwrap_or_default()
                                    .to_string_lossy()
                                    .into_owned(),
                                tint,
                                Action::PickAsset(fx.kind, Some((slot, true))),
                                cx,
                            )
                            .max_w(px(150.))
                            .min_w_0()
                            .overflow_hidden()
                            .h(px(26.)),
                        )
                    })
                    .child(
                        button(
                            "toggle",
                            state,
                            if fx.enabled { MINT } else { SOFT },
                            Action::Toggle(slot),
                            cx,
                        )
                        .h(px(26.)),
                    )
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
                    .child(div().flex_1())
                    .child(button(
                        "reset",
                        r.text("Reset", "重置"),
                        DIM,
                        Action::Reset,
                        cx,
                    ))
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
                        .when(self.show_hints(), |s| {
                            s.tooltip(ui::tooltip(r.text("Effect actions", "效果器操作")))
                        }),
                    )
                    .child(button(
                        "remove",
                        r.text("Remove", "移除"),
                        DIM,
                        Action::Remove,
                        cx,
                    )),
            )
            .child(controls)
    }
}
