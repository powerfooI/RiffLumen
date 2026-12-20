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

pub(crate) fn dial(fraction: f32, tint: u32) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |b, _, window, _| {
            let mut p = Pen {
                w: window,
                origin: b.origin,
            };
            let pt = |t: f32, r: f32| {
                let a = (0.75 + t * 1.5) * PI;
                (48. + a.cos() * r, 48. + a.sin() * r)
            };
            for i in 0..=30 {
                let f = i as f32 / 30.;
                p.line(
                    [pt(f, 42.), pt(f, if i % 5 == 0 { 46. } else { 44. })],
                    1.2,
                    if f <= fraction { tint } else { 0x525965 },
                );
            }
            p.line((0..=80).map(|i| pt(i as f32 / 80., 38.)), 3., 0x393f49);
            if fraction > 0.001 {
                p.line(
                    (0..=80).map(|i| pt(fraction * i as f32 / 80., 38.)),
                    3.,
                    tint,
                );
            }
            p.disk(48., 51., 33., rgb(0x0e1015));
            p.disk(48., 48., 32., fade(0x686e78, 0x222730));
            p.disk(48., 48., 30.5, rgb(0x101317));
            p.disk(48., 48., 28.8, fade(0x454b57, 0x242931));
            p.disk(48., 48., 23.5, fade(0x2e333d, 0x393f49));
            p.line([pt(fraction, 14.), pt(fraction, 28.)], 3.3, tint);
        },
    )
    .size(px(96.))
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
