//! Session-wide settings. The saved preset always remains available underneath.
use super::*;
use rifflumen::dsp::locks::Lock;

impl Studio {
    pub(super) fn setup_page(&self, short: bool, cx: &mut Context<Self>) -> Div {
        let r = &self.rig;
        let locks = r.session.locks();
        let mut cards = row().flex_1().min_h_0().gap_3();
        for (i, key) in Lock::ALL.into_iter().enumerate() {
            let (title, stage, color) = match key {
                Lock::Input => (r.text("Input trim", "输入增益"), "IN", MINT),
                Lock::Gate => (r.text("Noise gate", "噪声门"), "PRE", BLUE),
                Lock::Transpose => (r.text("Transpose", "移调"), "PRE", GOLD),
                Lock::Doubler => (r.text("Doubler", "双轨"), "POST", LILAC),
            };
            let held = locks.get(key);
            let active = held.is_some();
            let values = held.unwrap_or_else(|| key.source(r.session.board()));
            let mut card = col()
                .h_full()
                .min_w_0()
                .flex_1()
                .rounded_xl()
                .bg(rgb(SURFACE))
                .border_1()
                .border_color(rgb(if active { color } else { EDGE }))
                .p(px(if short { 12. } else { 16. }))
                .gap(px(if short { 12. } else { 20. }))
                .child(
                    row()
                        .justify_between()
                        .child(mono(format!("0{}   {stage}", i + 1), 12., color))
                        .child(ui::switch(
                            ("hold", i),
                            active,
                            color,
                            cx.listener(move |s, _: &bool, _, cx| {
                                s.apply(Action::ToggleLock(key), cx)
                            }),
                        )),
                )
                .child(strong(title, 17., FG));
            for (j, spec) in key.parameters().iter().enumerate() {
                let name = match spec.name {
                    "Input" => r.text("Trim", "增益"),
                    "Threshold" => r.text("Threshold", "阈值"),
                    "Release" => r.text("Release", "释放"),
                    "Range" => r.text("Range", "衰减"),
                    "Shift" => r.text("Shift", "半音"),
                    "Width" => r.text("Width", "宽度"),
                    _ => r.text("Mix", "混合"),
                };
                card = card.child(
                    ui::slider(("held", i * 3 + j))
                        .label(name)
                        .range(spec.min..=spec.max)
                        .step(spec.step)
                        .value(values[j])
                        .default_value(if key == Lock::Transpose && j == 0 {
                            0
                        } else {
                            spec.default
                        })
                        .display(format!("{} {}", values[j], spec.unit))
                        .accent(color)
                        .disabled(!active)
                        .on_change(cx.listener(move |s, &v, _, cx| {
                            s.apply(Action::LockValue(key, j, v), cx)
                        })),
                );
            }
            cards = cards.child(card.child(div().flex_1()).child(mono(
                if active {
                    r.text("LOCKED", "已锁定")
                } else {
                    r.text("FOLLOW PRESET", "随预设切换")
                },
                11.,
                if active { color } else { DIM },
            )));
        }
        col().flex_1().min_h_0().mx_5().mb_4().gap_3()
            .child(row().gap_2()
                .child(strong(r.text("Global locks","全局锁定"),19.,FG))
                .child(div().flex_1())
                .child(action_button("unlock",r.text("Release all","全部解锁"),GOLD,Action::UnlockAll,locks.count()>0,cx))
                .child(button("close-setup",Icon::Close.before("Esc"),DIM,Action::Back,cx)))
            .child(label(r.text("Keep these controls across presets and scenes. Locks replace matching pedals during monitoring only.","切换预设和场景时保留锁定值。锁定仅在监听时接管同类效果器，不会修改预设。"),13.,SOFT))
            .child(cards)
    }
}
