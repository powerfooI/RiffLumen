//! Small native vector drawings. All positions are in logical pixels.
use crate::instruments::TOLERANCE;
use crate::theme::{GOLD, MINT};
use gpui::{
    canvas, linear_color_stop, linear_gradient, point, prelude::*, px, quad, rgb, size, Background,
    Bounds, PathBuilder, Pixels, Point, Window,
};
use std::f32::consts::PI;
pub(crate) fn fade(top: u32, bottom: u32) -> Background {
    linear_gradient(
        180.,
        linear_color_stop(rgb(top), 0.),
        linear_color_stop(rgb(bottom), 1.),
    )
}

pub(crate) struct Pen<'a> {
    pub(crate) w: &'a mut Window,
    pub(crate) origin: Point<Pixels>,
}
impl Pen<'_> {
    fn xy(&self, x: f32, y: f32) -> Point<Pixels> {
        self.origin + point(px(x), px(y))
    }
    pub(crate) fn rect(&mut self, xy: [f32; 4], r: f32, bg: impl Into<Background>) {
        let [x, y, width, height] = xy;
        self.w.paint_quad(quad(
            Bounds::new(self.xy(x, y), size(px(width), px(height))),
            px(r),
            bg,
            px(0.),
            gpui::transparent_black(),
            Default::default(),
        ))
    }
    pub(crate) fn disk(&mut self, x: f32, y: f32, r: f32, bg: impl Into<Background>) {
        self.rect([x - r, y - r, 2. * r, 2. * r], r, bg);
    }
    pub(crate) fn line(
        &mut self,
        coords: impl IntoIterator<Item = (f32, f32)>,
        width: f32,
        color: u32,
    ) {
        let mut p = PathBuilder::stroke(px(width));
        for (i, (x, y)) in coords.into_iter().enumerate() {
            if i == 0 {
                p.move_to(self.xy(x, y))
            } else {
                p.line_to(self.xy(x, y))
            }
        }
        if let Ok(path) = p.build() {
            self.w.paint_path(path, rgb(color))
        }
    }
}

pub fn logo() -> impl IntoElement {
    canvas(
        |_, _, _| (),
        |b, _, window, _| {
            let mut p = Pen {
                w: window,
                origin: b.origin,
            };
            for (i, h) in [9., 19., 31., 13., 24., 14., 7.].into_iter().enumerate() {
                p.rect([i as f32 * 5., (32. - h) * 0.5, 3., h], 1.5, rgb(GOLD));
            }
        },
    )
    .w(px(33.))
    .h(px(32.))
}

/// Rotary control with a neutral marker and a lit arc. Large and compact
/// variants share the same angular scale and pointer coordinates.
pub(crate) fn dial(
    fraction: f32,
    neutral: f32,
    default: f32,
    tint: u32,
    compact: bool,
) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |b, _, window, _| {
            let mut p = Pen {
                w: window,
                origin: b.center(),
            };
            let k = f32::from(b.size.width) / 100.;
            let pt = |t: f32, r: f32| {
                let a = (0.75 + t * 1.5) * PI;
                (a.cos() * r * k, a.sin() * r * k)
            };
            // Tick lengths are different at each tenth of the range.
            let divisions = if compact { 20 } else { 40 };
            for i in 0..=divisions {
                let f = i as f32 / divisions as f32;
                let major = i % (divisions / 10) == 0;
                p.line(
                    [pt(f, 43.), pt(f, if major { 48. } else { 45. })],
                    if major { 1.25 } else { 0.85 },
                    if major { 0x9097a1 } else { 0x4f5661 },
                );
            }
            p.line((0..=80).map(|i| pt(i as f32 / 80., 39.)), 2.2, 0x3e444d);
            if (fraction - neutral).abs() > 0.001 {
                p.line(
                    (0..=72).map(|i| pt(neutral + (fraction - neutral) * i as f32 / 72., 39.)),
                    2.6,
                    tint,
                );
            }
            let (x, y) = pt(default, 45.5);
            p.disk(x, y, 1.65, rgb(tint));
            // Recess, raised bevel, turned metal rim and dark center cap.
            p.disk(0., 2. * k, 35.5 * k, fade(0x08090c, 0x292d33));
            p.disk(0., 0., 34. * k, rgb(0x090a0d));
            p.disk(0., 0., 32. * k, fade(0x9198a3, 0x23262b));
            p.disk(0., 0., 30.8 * k, fade(0x434955, 0x11131a));
            p.disk(0., 0., 27.5 * k, fade(0x101216, 0x525762));
            p.disk(0., 0., 26.1 * k, fade(0x575e69, 0x252931));
            p.disk(0., 0., 24.8 * k, fade(0x3e444f, 0x24272f));
            p.line([pt(fraction, 15.), pt(fraction, 31.)], 4. * k, 0x16191d);
            p.line([pt(fraction, 15.), pt(fraction, 31.)], 2.6 * k, 0xf7f5e9);
            let (x, y) = pt(fraction, 39.);
            p.disk(x, y, 2.15, rgb(tint));
        },
    )
    .size(px(if compact { 72. } else { 99. }))
    .flex_shrink_0()
}

/// A short grille in the unused section of a device faceplate.
pub fn grille() -> impl IntoElement {
    canvas(
        |_, _, _| (),
        |b, _, w, _| {
            let count = (f32::from(b.size.width) / 7.).min(36.) as i32;
            let mut p = Pen {
                w,
                origin: b.center(),
            };
            for i in 0..count {
                let x = 7. * (i as f32 - count as f32 * 0.5) + 2.;
                p.rect([x, -6., 3., 13.], 1.5, rgb(0x30343b));
                p.rect([x, -7., 3., 13.], 1.5, rgb(0x101216));
            }
        },
    )
    .h(px(18.))
    .min_w_0()
    .flex_1()
}

pub(crate) fn tuning_scale(cents: Option<f32>) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |b, _, window, _| {
            let w = f32::from(b.size.width);
            let mut p = Pen {
                w: window,
                origin: b.origin,
            };
            let x = |v: f32| (w - 10.) * (0.5 + v.clamp(-50., 50.) / 100.) + 5.;
            p.rect(
                [x(-TOLERANCE), 4., x(TOLERANCE) - x(-TOLERANCE), 47.],
                4.,
                rgb(0x1b3e38),
            );
            for i in -25..=25 {
                let h = if i == 0 {
                    42.
                } else if i % 5 == 0 {
                    27.
                } else {
                    13.
                };
                p.rect(
                    [x(2. * i as f32) - 1., 27. - h * 0.5, 2., h],
                    1.,
                    rgb(if i == 0 { MINT } else { 0x778291 }),
                );
            }
            if let Some(v) = cents {
                p.rect(
                    [x(v) - 2., 0., 4., 55.],
                    2.,
                    rgb(if v.abs() <= TOLERANCE { MINT } else { GOLD }),
                );
            }
        },
    )
    .h(px(56.))
    .w_full()
}
