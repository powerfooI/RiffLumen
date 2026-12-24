//! Button icons share a 14 pt canvas. Coordinates are relative to its center.
use crate::drawing::Pen;
use gpui::{canvas, point, prelude::*, px, rgb, PathBuilder};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Icon {
    Up,
    Down,
    Left,
    Right,
    Plus,
    Minus,
    Close,
    Check,
    More,
    Star { filled: bool },
    Refresh,
    Undo,
    Redo,
    Return,
    Play,
    Pause,
    Stop,
    Repeat,
    Dot,
    Ring,
    Help,
    Search,
    Power,
    Swap,
    Library,
    Sliders,
    Language,
    Midi,
    Folder,
    Clock,
    Wave,
    Tune,
    Meter,
    Input,
    Gate,
    Double,
    Speaker,
    Muted,
    Bypass,
    Drum,
}

impl Icon {
    pub fn vertical(up: bool) -> Self {
        if up {
            Self::Up
        } else {
            Self::Down
        }
    }

    pub fn draw(self, tint: u32) -> impl IntoElement {
        canvas(
            |_, _, _| (),
            move |bounds, _, window, _| {
                let mut pen = Pen {
                    w: window,
                    origin: bounds.center(),
                };
                self.paint(&mut pen, tint);
            },
        )
        .size(px(14.))
        .flex_shrink_0()
    }

    fn paint(self, p: &mut Pen<'_>, tint: u32) {
        use Icon::*;
        let color = rgb(tint);
        let xy = |x, y| point(px(x), px(y));
        let mut path = PathBuilder::stroke(px(1.5));
        match self {
            Search | Clock | Power | Midi | Language | Bypass | Drum => {
                let ring = |p: &mut Pen, x: f32, y: f32, r: f32, lo: f32, hi: f32| {
                    p.line(
                        (0..=32).map(|i| {
                            let a = (lo + (hi - lo) * i as f32 / 32.) * std::f32::consts::PI;
                            (x + r * a.cos(), y + r * a.sin())
                        }),
                        1.35,
                        tint,
                    );
                };
                match self {
                    Search => {
                        ring(p, -1.4, -1.4, 4.2, 0., 2.);
                        p.line([(1.7, 1.7), (5.6, 5.6)], 1.65, tint);
                    }
                    Power => {
                        ring(p, 0., 0.7, 5., -0.3, 1.3);
                        p.rect([-0.8, -6., 1.6, 6.5], 0.8, color);
                    }
                    _ => {
                        ring(p, 0., 0., 5.7, 0., 2.);
                        match self {
                            Language => {
                                p.line([(-5., 0.), (5., 0.)], 1., tint);
                                p.line(
                                    (0..=32).map(|i| {
                                        let a = std::f32::consts::PI * i as f32 / 16.;
                                        (2.6 * a.cos(), 5.5 * a.sin())
                                    }),
                                    1.,
                                    tint,
                                );
                            }
                            Midi => {
                                for (x, y) in
                                    [(-3.3, 0.), (-2.3, -2.4), (0., -3.5), (2.3, -2.4), (3.3, 0.)]
                                {
                                    p.disk(x, y, 0.92, color);
                                }
                                p.rect([-1.4, 3.2, 2.8, 1.6], 0.4, color);
                            }
                            Bypass => p.line([(-4., 4.), (4., -4.)], 1.4, tint),
                            Drum => {
                                ring(p, 0., 0., 2., 0., 2.);
                            }
                            _ => p.line([(0., -3.6), (0., 0.), (2.8, 1.7)], 1.35, tint),
                        }
                    }
                }
                return;
            }
            Swap => {
                for d in [1., -1.] {
                    p.line(
                        [
                            (-5.5 * d, -2.5 * d),
                            (4.8 * d, -2.5 * d),
                            (2.2 * d, -5.1 * d),
                        ],
                        1.4,
                        tint,
                    );
                }
                return;
            }
            Library => {
                for x in [-5.6, -2.3, 1.] {
                    p.rect([x, -5., 1.45, 10.], 0.4, color);
                }
                p.line([(3.5, -4.8), (5.7, 4.8)], 1.5, tint);
                return;
            }
            Folder => {
                p.line(
                    [
                        (-6., 4.5),
                        (-6., -4.6),
                        (-1.7, -4.6),
                        (0., -2.6),
                        (6., -2.6),
                        (6., 4.5),
                        (-6.6, 4.5),
                    ],
                    1.35,
                    tint,
                );
                return;
            }
            Sliders => {
                for (y, x) in [(-4., 2.), (0., -2.5), (4., 1.)] {
                    p.rect([-6., y - 0.6, 12., 1.2], 0.6, color);
                    p.disk(x, y, 1.7, color);
                }
                return;
            }
            Wave => {
                for (i, h) in [3., 8., 12., 6., 9., 3.].into_iter().enumerate() {
                    p.rect([i as f32 * 2.25 - 6.3, -h / 2., 1.35, h], 0.66, color);
                }
                return;
            }
            Meter => {
                for (i, h) in [5., 9., 12., 7.].into_iter().enumerate() {
                    p.rect([i as f32 * 3. - 5.5, 6. - h, 1.9, h], 0.6, color);
                }
                return;
            }
            Gate => {
                p.line([(-6., 4.), (-2., 4.), (1., -4.), (6., -4.)], 1.6, tint);
                return;
            }
            Tune => {
                for d in [-1., 1.] {
                    p.line([(-5. * d, 3.), (2. * d, -4.), (2. * d, 0.)], 1.5, tint);
                }
                return;
            }
            Input => {
                p.line([(-6., 0.), (1., 0.)], 1.4, tint);
                p.line([(-1., -3.), (2., 0.), (-1., 3.)], 1.4, tint);
                p.line([(2., -5.), (5., -5.), (5., 5.), (2., 5.)], 1.4, tint);
                return;
            }
            Double => {
                for (x, y) in [(-5.5, -5.5), (-1.5, -1.5)] {
                    p.line(
                        [
                            (x, y),
                            (x + 7., y),
                            (x + 7., y + 7.),
                            (x, y + 7.),
                            (x, y - 0.6),
                        ],
                        1.25,
                        tint,
                    );
                }
                return;
            }
            Speaker | Muted => {
                p.line(
                    [
                        (-6., -2.),
                        (-3.6, -2.),
                        (-0.5, -4.8),
                        (-0.5, 4.8),
                        (-3.6, 2.),
                        (-6., 2.),
                        (-6., -2.6),
                    ],
                    1.35,
                    tint,
                );
                if self == Muted {
                    for d in [-1., 1.] {
                        p.line([(2., d * 2.), (6., -d * 2.)], 1.45, tint);
                    }
                } else {
                    for r in [2.6, 5.4] {
                        p.line(
                            (0..=12).map(|i| {
                                let a = (i as f32 - 6.) * 0.125;
                                (r * a.cos(), r * a.sin())
                            }),
                            1.4,
                            tint,
                        );
                    }
                }
                return;
            }
            Up | Down | Left | Right => {
                let d = if matches!(self, Up | Left) { -2. } else { 2. };
                let (a, b, c) = if matches!(self, Up | Down) {
                    ((-4., -d), (0., d), (4., -d))
                } else {
                    ((-d, -4.), (d, 0.), (-d, 4.))
                };
                // Separate arms avoid a miter extending past the center line.
                for end in [a, c] {
                    p.line([end, b], 1.6, tint);
                    p.disk(end.0, end.1, 0.8, color);
                }
                p.disk(b.0, b.1, 0.8, color);
                return;
            }
            Plus | Minus => {
                p.rect([-5., -0.8, 10., 1.6], 0.8, color);
                if self == Plus {
                    p.rect([-0.8, -5., 1.6, 10.], 0.8, color);
                }
                return;
            }
            Close => {
                for x in [-4., 4.] {
                    p.line([(x, -4.), (-x, 4.)], 1.6, tint);
                    p.disk(x, -4., 0.8, color);
                    p.disk(-x, 4., 0.8, color);
                }
                return;
            }
            More => {
                for x in [-5., 0., 5.] {
                    p.disk(x, 0., 1.35, color);
                }
                return;
            }
            Star { filled } => {
                // Round each corner so the outline and fill have the same silhouette.
                let s = if filled { 1.1 } else { 1. };
                path = if filled {
                    PathBuilder::fill()
                } else {
                    PathBuilder::stroke(px(1.3))
                };
                let corners = [
                    (0., -6.),
                    (1.85, -2.1),
                    (6.2, -1.5),
                    (3.05, 1.5),
                    (3.8, 5.9),
                    (0., 3.85),
                    (-3.8, 5.9),
                    (-3.05, 1.5),
                    (-6.2, -1.5),
                    (-1.85, -2.1),
                ];
                let mut prev = corners[corners.len() - 1];
                for (i, &(x, y)) in corners.iter().enumerate() {
                    let edge = |(a, b)| xy(s * (x + 0.14 * (a - x)), s * (y + 0.14 * (b - y)));
                    if i == 0 {
                        path.move_to(edge(prev));
                    } else {
                        path.line_to(edge(prev));
                    }
                    path.curve_to(edge(corners[(i + 1) % corners.len()]), xy(s * x, s * y));
                    prev = (x, y);
                }
                path.close();
            }
            Refresh => {
                path.move_to(xy(5., 0.));
                path.arc_to(xy(5., 5.), px(0.), true, true, xy(3.54, -3.54));
                path.move_to(xy(3.9, -5.75));
                path.line_to(xy(3.9, -2.9));
                path.line_to(xy(0.6, -2.9));
            }
            Undo | Redo => {
                let d = if self == Undo { 1. } else { -1. };
                path.move_to(xy(-1.5 * d, -5.25));
                path.line_to(xy(-4.5 * d, -2.25));
                path.line_to(xy(-1.5 * d, 0.75));
                path.move_to(xy(-4.5 * d, -2.25));
                path.line_to(xy(1.25 * d, -2.25));
                path.arc_to(
                    xy(3.5, 3.5),
                    px(0.),
                    false,
                    self == Undo,
                    xy(1.25 * d, 4.75),
                );
                path.line_to(xy(-2. * d, 4.75));
            }
            Return => {
                path.move_to(xy(-1.5, -1.5));
                path.line_to(xy(-4.5, 1.5));
                path.line_to(xy(-1.5, 4.5));
                path.move_to(xy(-4.5, 1.5));
                path.line_to(xy(4.75, 1.5));
                path.line_to(xy(4.75, -5.));
            }
            Play => {
                path = PathBuilder::fill();
                path.move_to(xy(-4.75, -4.5));
                path.curve_to(xy(-3.25, -5.25), xy(-4.75, -6.1));
                path.line_to(xy(4.25, -0.85));
                path.curve_to(xy(4.25, 0.85), xy(5.75, 0.));
                path.line_to(xy(-3.25, 5.25));
                path.curve_to(xy(-4.75, 4.5), xy(-4.75, 6.1));
                path.close();
            }
            Pause => {
                for x in [-4.5, 1.5] {
                    p.rect([x, -5., 3., 10.], 0.8, color);
                }
                return;
            }
            Stop => {
                p.rect([-4.5, -4.5, 9., 9.], 1., color);
                return;
            }
            Repeat => {
                for d in [-1., 1.] {
                    path.move_to(xy(-5.5 * d, 0.5 * d));
                    path.line_to(xy(-5.5 * d, -d));
                    path.curve_to(xy(-3. * d, -3.5 * d), xy(-5.5 * d, -3.5 * d));
                    path.line_to(xy(4.5 * d, -3.5 * d));
                    path.move_to(xy(2.5 * d, -5.75 * d));
                    path.line_to(xy(4.75 * d, -3.5 * d));
                    path.line_to(xy(2.5 * d, -1.25 * d));
                }
            }
            Check => {
                p.line([(-4.5, 0.), (-1.5, 3.), (4.5, -3.)], 1.8, tint);
                return;
            }
            Dot => {
                p.disk(0., 0., 4., color);
                return;
            }
            Ring | Help => {
                let r = if self == Ring { 3.5 } else { 6. };
                path.move_to(xy(-r, 0.));
                for x in [r, -r] {
                    path.arc_to(xy(r, r), px(0.), false, true, xy(x, 0.));
                }
                path.close();
                if self == Help {
                    path.move_to(xy(-1.8, -1.6));
                    path.cubic_bezier_to(xy(1.7, -1.6), xy(-1.8, -3.8), xy(1.7, -3.8));
                    path.cubic_bezier_to(xy(0., 1.2), xy(1.7, -0.2), xy(0., -0.4));
                    p.disk(0., 3., 0.85, color);
                }
            }
        }
        path.translate(p.origin);
        if let Ok(path) = path.build() {
            p.w.paint_path(path, color);
        }
    }
}
