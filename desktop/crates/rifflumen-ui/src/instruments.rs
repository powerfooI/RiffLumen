use crate::{
    col,
    drawing::{self, Pen},
    mono, row, strong,
    theme::*,
};
use gpui::{canvas, prelude::*, px, rgb, Div, SharedString};
use std::sync::Arc;

fn dbfs(linear: f32) -> f32 {
    if linear.is_finite() && linear > 0. {
        20. * linear.log10()
    } else {
        f32::NEG_INFINITY
    }
}

/// Linear amplitude referenced to full scale, with 60 dB of visible range.
pub fn level_meter(name: impl Into<SharedString>, linear: f32, limiting: bool) -> Div {
    let db = dbfs(linear);
    let f = ((db + 60.) / 60.).clamp(0., 1.);
    let warning = limiting || db > -3.;
    let value = if db < -60. {
        "−∞ dBFS".into()
    } else {
        format!("{db:.1} dBFS")
    };
    row()
        .gap(px(GAP))
        .w_full()
        .child(mono(name, CAPTION, DIM).w(px(31.)))
        .child(
            canvas(
                |_, _, _| (),
                move |b, _, w, _| {
                    let width = f32::from(b.size.width);
                    let mut p = Pen {
                        w,
                        origin: b.origin,
                    };
                    p.rect([0., 0., width, 6.], 1., rgb(EDGE));
                    if f > 0. {
                        p.rect(
                            [0., 0., width * f, 6.],
                            1.,
                            rgb(if warning { GOLD } else { MINT }),
                        );
                    }
                    // Ten dB divisions and finer subdivisions in the last 10 dB.
                    for cut in [50., 40., 30., 20., 10., 6., 3.] {
                        let x = (width * (1. - cut / 60.)).round();
                        p.rect([x, 0., 1., 6.], 0., rgb(WELL));
                    }
                },
            )
            .flex_1()
            .h(px(6.)),
        )
        .child(
            mono(value, CAPTION, if warning { GOLD } else { DIM })
                .w(px(76.))
                .text_right(),
        )
}

pub(crate) const TOLERANCE: f32 = 3.;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tuning {
    Flat,
    Center,
    Sharp,
}
pub struct Pitch {
    pub name: SharedString,
    pub hz: f32,
    pub cents: f32,
}
impl Pitch {
    pub fn tuning(&self) -> Tuning {
        if self.cents.abs() <= TOLERANCE {
            Tuning::Center
        } else if self.cents < 0. {
            Tuning::Flat
        } else {
            Tuning::Sharp
        }
    }
}

/// Supply the localized status text separately, including the idle prompt.
pub fn tuner(note: Option<Pitch>, status: impl Into<SharedString>) -> Div {
    let note = note.filter(|p| p.hz.is_finite() && p.hz > 0. && p.cents.is_finite());
    let cents = note.as_ref().map(|p| p.cents);
    let color = if note.as_ref().is_some_and(|p| p.tuning() == Tuning::Center) {
        MINT
    } else {
        GOLD
    };
    let frequency = note
        .as_ref()
        .map_or("— Hz".into(), |p| format!("{:.1} Hz", p.hz));
    let name = note.map_or_else(|| "—".into(), |p| p.name);
    row()
        .flex_1()
        .gap_5()
        .child(
            col()
                .bg(rgb(WELL))
                .rounded_lg()
                .py_3()
                .w(px(158.))
                .items_center()
                .child(strong(name, 44., color))
                .child(mono(frequency, 14., FG)),
        )
        .child(
            col()
                .flex_1()
                .gap(px(GAP))
                .items_center()
                .child(mono(
                    cents.map_or("— cents".into(), |v| format!("{v:+.1} cents")),
                    15.,
                    color,
                ))
                .child(drawing::tuning_scale(cents))
                .child(
                    row()
                        .w_full()
                        .justify_between()
                        .child(mono("♭  −50", 12., DIM))
                        .child(strong(status, 14., FG))
                        .child(mono("+50  ♯", 12., DIM)),
                ),
        )
}

/// Peak envelope from precomputed, uniformly spaced bins. No I/O or decoding.
pub fn waveform(peaks: Arc<[f32]>, position: f32, tint: u32) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |b, _, window, _| {
            let (w, h) = (f32::from(b.size.width), f32::from(b.size.height));
            let mut p = Pen {
                w: window,
                origin: b.origin,
            };
            let columns = ((w / 3.).floor() as usize).max(1).min(peaks.len());
            let pos = if position.is_finite() {
                position.clamp(0., 1.)
            } else {
                0.
            };
            for i in 0..columns {
                let a = i * peaks.len() / columns;
                let z = (i + 1) * peaks.len() / columns;
                let peak = peaks[a..z]
                    .iter()
                    .filter(|v| v.is_finite())
                    .fold(0_f32, |p, v| p.max(v.abs()))
                    .min(1.);
                // A square-root display scale keeps quieter passages visible.
                let height = (peak.sqrt() * h).max(1.);
                let x = i as f32 * w / columns as f32;
                p.rect(
                    [
                        x,
                        (h - height) / 2.,
                        (w / columns as f32 - 1.).max(1.),
                        height,
                    ],
                    1.,
                    rgb(if x < pos * w { tint } else { 0x495465 }),
                );
            }
            if columns > 0 {
                // Match GPUI's device-pixel rounding for the seek thumb.
                let scale = p.w.scale_factor();
                let x = (pos * w * scale).round() / scale;
                p.rect([x - 0.5, 0., 1., h], 0., rgb(FG));
            }
        },
    )
    .h(px(70.))
    .w_full()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn center_band_includes_both_edges() {
        let tuning = |cents| {
            Pitch {
                name: "A2".into(),
                hz: 110.,
                cents,
            }
            .tuning()
        };
        assert_eq!(tuning(-3.), Tuning::Center);
        assert_eq!(tuning(3.), Tuning::Center);
        assert_eq!(tuning(-3.1), Tuning::Flat);
        assert_eq!(tuning(3.1), Tuning::Sharp);
    }
    #[test]
    fn meter_uses_linear_amplitude_and_handles_silence() {
        for v in [0., -1., f32::NAN, f32::INFINITY] {
            assert_eq!(dbfs(v), f32::NEG_INFINITY);
        }
        assert_eq!(dbfs(1.), 0.);
        assert!((dbfs(0.5) + 6.0206).abs() < 0.001);
    }
}
