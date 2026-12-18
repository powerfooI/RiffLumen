// One braille cell gives us two columns and four rows of dots, making the
// radial scale roughly circular on a 1:2 terminal font.
use super::view::{DIM, INK, RAIL};
use ratatui_core::{buffer::Buffer, layout::Rect, style::Color};
use std::f32::consts::PI;

pub(super) fn draw(buf: &mut Buffer, area: Rect, value: f32, accent: Color) {
    let span = 1.5 * PI;
    let pointer = (value - 0.5) * span;
    let (sin, cos) = pointer.sin_cos();
    let radius = (area.height * 2).min(area.width) as f32;
    for row in 0..area.height {
        for col in 0..area.width {
            let mut bits = 0;
            let mut color = RAIL;
            for (dx, column) in [[1, 2, 4, 64], [8, 16, 32, 128]].iter().enumerate() {
                for (dy, dot) in column.iter().enumerate() {
                    let x = (col * 2) as f32 + dx as f32 + 0.5 - area.width as f32;
                    let y = (area.height * 2) as f32 - (row * 4) as f32 - dy as f32 - 0.5;
                    let r = x.hypot(y);
                    let angle = x.atan2(y);
                    let along = x * sin + y * cos;
                    let across = (x * cos - y * sin).abs();
                    if r >= radius {
                        continue;
                    }
                    if along > radius * 0.12
                        && along < radius * 0.62
                        && across < (radius * 0.06).max(0.72)
                    {
                        bits |= dot;
                        color = INK;
                    } else if angle.abs() <= span / 2. {
                        let tick = ((angle / span * 32.).round() - angle / span * 32.).abs();
                        if r >= radius * 0.72 && r <= radius * 0.88
                            || (radius > 12. && r > radius * 0.93 && tick < 0.21)
                        {
                            bits |= dot;
                            if angle <= pointer {
                                color = accent;
                            }
                        }
                    }
                    if r < 1.25 {
                        bits |= dot;
                        color = DIM;
                    }
                }
            }
            if bits != 0 {
                buf[(area.x + col, area.y + row)]
                    .set_char(char::from_u32(0x2800 + bits).unwrap())
                    .set_fg(color);
            }
        }
    }
}
