//! Log-frequency editor with an optional pre/post analyzer overlay.
use super::*;
use rifflumen::{
    dsp::peq::{Response, Shape, Slope, BANDS},
    preset::Pedal,
};
use ui::{Curve, CurveEvent, Handle};

const COLORS: [u32; BANDS] = [MINT, BLUE, GOLD, LILAC];
const PLOT_DB: f32 = 18.;
fn frequency(x: f32) -> f32 {
    20. * 1000f32.powf(x)
}
fn position(hz: f32) -> f32 {
    (hz / 20.).log10() / 3.
}
fn height(db: f32) -> f32 {
    0.5 + db / (2. * PLOT_DB)
}

impl Studio {
    pub(super) fn peq_editor(&self, slot: Slot, fx: &Pedal, cx: &mut Context<Self>) -> Div {
        let r = &self.rig;
        let selected = r.band;
        let Some(response) = Response::from_pedal(fx, r.session.format().rate) else {
            return div();
        };
        let curve = (0..=320)
            .map(|i| height(response.gain_db(frequency(i as f32 / 320.))))
            .collect();
        let handles = COLORS
            .iter()
            .enumerate()
            .map(|(i, &color)| Handle {
                x: position(f32::from(fx.values[i * 3])),
                y: if fx.voicing.bands[i] == Shape::Notch {
                    0.
                } else {
                    height(f32::from(fx.values[i * 3 + 1]))
                },
                color,
            })
            .collect();
        let mut plot = Curve::new(
            ("peq", slot.lane * 64 + slot.index),
            curve,
            handles,
            selected,
            cx.listener(move |s, &event, _, cx| match event {
                CurveEvent::Begin(i) => {
                    s.rig.band = i;
                    s.apply(Action::Gesture(i * 3, true), cx);
                }
                CurveEvent::Move(i, x, y) => {
                    let hz = frequency(x).round() as i16;
                    let gain = if let Some(fx) = slot
                        .pedal(s.rig.session.board())
                        .filter(|fx| fx.voicing.bands[i] == Shape::Notch)
                    {
                        fx.values[i * 3 + 1]
                    } else {
                        ((2. * y - 1.) * PLOT_DB).round() as i16
                    };
                    s.apply(Action::EqPoint(slot, i, [hz, gain]), cx);
                }
                CurveEvent::End => s.apply(Action::Gesture(0, false), cx),
            }),
        );
        if let Some(t) = &r.analyzer.trace {
            let scaled = |values: &[f32]| values.iter().map(|db| 1. + db / 90.).collect();
            plot = plot
                .overlay(0x4d89b7, scaled(&t.before))
                .overlay(0x44b897, scaled(&t.after))
                .overlay(LILAC, scaled(&r.analyzer.peaks));
        }
        let mut tabs = ui::segments().flex_shrink_0();
        for (i, color) in COLORS.into_iter().chain([DIM]).enumerate() {
            let title = if i == BANDS {
                r.text("Cuts", "高低切").to_owned()
            } else {
                format!("B{}", i + 1)
            };
            tabs = tabs.child(
                button(("band", i), title, color, Action::Band(i), cx)
                    .h(px(25.))
                    .flex_1()
                    .bg(rgb(if selected == i { EDGE } else { WELL })),
            );
        }
        let scale = row()
            .justify_between()
            .child(mono("20 Hz", 10., DIM))
            .child(mono("200", 10., DIM))
            .child(mono("2k", 10., DIM))
            .child(mono("20k", 10., DIM));
        let graph = col()
            .flex_1()
            .min_w_0()
            .h_full()
            .py_2()
            .pl_3()
            .gap_1()
            .child(tabs)
            .child(
                row()
                    .flex_1()
                    .min_h_0()
                    .gap_1()
                    .child(
                        col()
                            .h_full()
                            .justify_between()
                            .items_end()
                            .child(mono("+18", 10., SOFT))
                            .child(mono("0", 10., SOFT))
                            .child(mono("−18", 10., SOFT)),
                    )
                    .child(plot),
            )
            .child(scale.ml_5());
        let mut config = fx.voicing;
        let mut choices = row().gap_1().flex_shrink_0();
        if selected < BANDS {
            for (i, (shape, title)) in [
                (Shape::Bell, r.text("Bell", "钟形")),
                (Shape::LowShelf, r.text("Low shelf", "低架")),
                (Shape::HighShelf, r.text("High shelf", "高架")),
                (Shape::Notch, r.text("Notch", "陷波")),
            ]
            .into_iter()
            .enumerate()
            {
                config.bands[selected] = shape;
                choices = choices.child(
                    button(
                        ("peq-mode", i),
                        title,
                        if fx.voicing.bands[selected] == shape {
                            GOLD
                        } else {
                            DIM
                        },
                        Action::Filter(config),
                        cx,
                    )
                    .bg(rgb(if fx.voicing.bands[selected] == shape {
                        WARM
                    } else {
                        WELL
                    }))
                    .flex_1()
                    .px_1()
                    .h(px(24.)),
                );
            }
        } else {
            for i in 0..2 {
                let (next, slope) = match config.cuts[i] {
                    Slope::Six => (Slope::Twelve, 6),
                    Slope::Twelve => (Slope::TwentyFour, 12),
                    Slope::TwentyFour => (Slope::Six, 24),
                };
                let mut config = fx.voicing;
                config.cuts[i] = next;
                choices = choices.child(
                    button(
                        ("slope", i),
                        format!("{}  {slope} dB/oct", ["Low", "High"][i]),
                        BLUE,
                        Action::Filter(config),
                        cx,
                    )
                    .flex_1()
                    .px_1()
                    .h(px(24.)),
                );
            }
        }
        let mut controls = row().w_full().h_full().flex_shrink_0();
        let first = selected * 3;
        for (i, &value) in fx.values.iter().enumerate().skip(first).take(3) {
            if selected < BANDS && fx.voicing.bands[selected] == Shape::Notch && i == first + 1 {
                continue;
            }
            controls = controls.child(self.parameter_control(
                Kind::Peq,
                i,
                value,
                COLORS.get(selected).copied().unwrap_or(BLUE),
                true,
                cx,
            ));
        }
        row().flex_1().min_h_0().gap_2().child(graph).child(
            col()
                .h_full()
                .w(px(360.))
                .flex_shrink_0()
                .pt_2()
                .pr_2()
                .child(choices)
                .child(controls.flex_1().min_h_0()),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn frequency_axis_and_centers_round_trip() {
        for hz in [20., 50., 100., 200., 400., 1600., 6400., 20000.] {
            assert_eq!(frequency(position(hz)).round(), hz);
        }
        assert_eq!([height(-18.), height(0.), height(18.)], [0., 0.5, 1.]);
    }
}
