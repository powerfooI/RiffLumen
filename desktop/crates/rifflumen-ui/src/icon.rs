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
