//! User-defined names in flexible rows. Resolve the visible text only after
//! GPUI has assigned space to the neighbouring buttons.
use gpui::{
    div, prelude::*, px, rgb, size, App, Bounds, Div, ElementId, GlobalElementId,
    InspectorElementId, LayoutId, Pixels, ShapedLine, SharedString, Window,
};

/// Keep a distinguishing suffix (e.g. a take number) visible on one line.
pub fn name(text: impl Into<SharedString>, size: f32, tint: u32) -> Div {
    name_label(text.into(), size, tint, false, None)
}

/// Reserve two lines, centring short names vertically.
pub fn name_block(text: impl Into<SharedString>, size: f32, tint: u32) -> Div {
    name_label(text.into(), size, tint, true, None)
}

/// Give the second line to the name when it would otherwise be cut off.
pub fn name_with_detail(
    text: impl Into<SharedString>,
    tint: u32,
    detail: impl Into<SharedString>,
    muted: u32,
) -> Div {
    name_label(
        text.into(),
        crate::theme::BODY,
        tint,
        true,
        Some((single_line(detail.into()), muted)),
    )
}

fn single_line(text: SharedString) -> SharedString {
    if text.contains(['\r', '\n']) {
        text.replace(['\r', '\n'], " ").into()
    } else {
        text
    }
}

fn name_label(
    text: SharedString,
    size: f32,
    tint: u32,
    wrap: bool,
    detail: Option<(SharedString, u32)>,
) -> Div {
    div()
        .flex()
        .min_w_0()
        .overflow_hidden()
        .text_size(px(size))
        .text_color(rgb(tint))
        .child(Name {
            text: single_line(text),
            wrap,
            detail,
        })
}

struct Name {
    text: SharedString,
    wrap: bool,
    detail: Option<(SharedString, u32)>,
}

impl IntoElement for Name {
    type Element = Self;
    fn into_element(self) -> Self {
        self
    }
}

fn shape(text: SharedString, window: &Window) -> ShapedLine {
    let style = window.text_style();
    let font_size = style.font_size.to_pixels(window.rem_size());
    let run = style.to_run(text.len());
    window
        .text_system()
        .shape_line(text, font_size, &[run], None)
}

fn shorten(
    line: &ShapedLine,
    width: Pixels,
    continuation: bool,
    measure: impl Fn(SharedString) -> ShapedLine,
) -> ShapedLine {
    let dots = measure("…".into());
    let available = width - dots.width;
    if available <= px(0.) {
        return dots;
    }
    // On two lines the first already contains the prefix. Keep all the
    // remaining space for the model variant or take number at the end.
    let left = if continuation {
        0
    } else {
        line.index_for_x(available * 0.5).unwrap_or(0)
    };
    let prefix = head_text(&line.text, left);
    let right = line
        .index_for_x(line.width - (available - line.x_for_index(prefix.len())))
        .unwrap_or(line.len());
    // Use glyph boundaries for the suffix too, even for CJK or emoji.
    let tail = line
        .runs
        .iter()
        .flat_map(|run| &run.glyphs)
        .find(|g| g.index > right)
        .map_or(line.len(), |g| g.index);
    let suffix = tail_text(&line.text, tail);
    let shortened = measure(format!("{prefix}…{suffix}").into());
    // Reshaping can change kerning at the join.
    if shortened.width <= width {
        shortened
    } else if !prefix.is_empty() {
        measure(format!("…{suffix}").into())
    } else {
        dots
    }
}

// Prefer whole words at the cut, but don't discard most of a short side.
fn head_text(s: &str, left: usize) -> &str {
    let prefix = s[..left].trim_end();
    if prefix.len() < left || s[left..].starts_with(' ') {
        return prefix;
    }
    prefix
        .rsplit_once(' ')
        .map(|(a, _)| a)
        .filter(|a| a.len() * 5 >= prefix.len() * 2)
        .unwrap_or(prefix)
}

fn tail_text(s: &str, right: usize) -> &str {
    let suffix = s[right..].trim_start();
    if suffix.len() < s.len() - right || s[..right].ends_with([' ', '_', '-']) {
        return suffix;
    }
    suffix
        .split_once([' ', '_'])
        .map(|(_, b)| b)
        .filter(|b| b.len() * 2 >= suffix.len())
        .unwrap_or(suffix)
}

fn split_at(line: &ShapedLine, width: Pixels) -> usize {
    let end = line.index_for_x(width).unwrap_or(line.len());
    let min = if line.width > width * 2. {
        width * 0.55
    } else {
        (width * 0.55).max(line.width - width)
    };
    line.text[..end]
        .rfind([' ', '_', '-'])
        .map(|i| i + 1)
        .filter(|&i| line.x_for_index(i) >= min)
        .unwrap_or(end)
}

impl Element for Name {
    type RequestLayoutState = ShapedLine;
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        None
    }
    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        _: &mut App,
    ) -> (LayoutId, ShapedLine) {
        let line = shape(self.text.clone(), window);
        let height = (line.font_size * 1.23).ceil() * if self.wrap { 2. } else { 1. };
        let natural = size(line.width.ceil(), height);
        let id = window.request_measured_layout(
            gpui::Style {
                flex_grow: 1.,
                min_size: size(px(0.).into(), gpui::Length::Auto),
                ..Default::default()
            },
            move |_, _, _, _| natural,
        );
        (id, line)
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut ShapedLine,
        _: &mut Window,
        _: &mut App,
    ) {
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        line: &mut ShapedLine,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        let width = bounds.right().min(window.content_mask().bounds.right()) - bounds.left();
        if width <= px(0.) {
            return;
        }
        let mut origin = bounds.origin;
        let mut height = bounds.size.height;
        if self.wrap && line.width <= width {
            if let Some((detail, tint)) = &self.detail {
                let mut style = window.text_style();
                style.font_weight = gpui::FontWeight::NORMAL;
                style.color = rgb(*tint).into();
                let measure = |text: SharedString| {
                    let run = style.to_run(text.len());
                    window
                        .text_system()
                        .shape_line(text, px(crate::theme::CAPTION), &[run], None)
                };
                let mut second = measure(detail.clone());
                if second.width > width {
                    second = shorten(&second, width, false, measure);
                }
                height /= 2.;
                let _ = line.paint(origin, height, window, cx);
                origin.y += height;
                let _ = second.paint(origin, height, window, cx);
                return;
            }
        }
        let rest;
        let mut last = &*line;
        if self.wrap && line.width > width {
            let at = split_at(line, width);
            if at > 0 {
                height /= 2.;
                let head = shape(line.text[..at].trim_end().to_owned().into(), window);
                let _ = head.paint(origin, height, window, cx);
                origin.y += height;
                rest = shape(line.text[at..].trim_start().to_owned().into(), window);
                last = &rest;
            }
        }
        let clipped;
        if last.width > width {
            clipped = shorten(last, width, self.wrap, |s| shape(s, window));
            last = &clipped;
        }
        if last.width <= width {
            let _ = last.paint(origin, height, window, cx);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn elide(s: &str, left: usize, right: usize) -> String {
        format!("{}…{}", head_text(s, left), tail_text(s, right))
    }

    #[test]
    fn preserves_complete_words_at_both_boundaries() {
        let s = "Studio Recording Interface USB (Demo)";
        assert_eq!(
            elide(s, "Studio Record".len(), s.find("terface").unwrap()),
            "Studio…USB (Demo)"
        );
        assert_eq!(
            elide(s, "Studio Recording ".len(), s.find(" USB").unwrap()),
            "Studio Recording…USB (Demo)"
        );
    }

    #[test]
    fn keeps_distinguishing_take_numbers() {
        for n in ["01", "02"] {
            let s = format!("Morning Drive - Rhythm Guitar Take {n}");
            assert_eq!(
                elide(&s, 10, s.find("tar").unwrap()),
                format!("Morning…Take {n}")
            );
        }
    }

    #[test]
    fn continuation_preserves_variant_and_extension() {
        let s = "LongCapture_Rhythm_Bright_v3.nam";
        assert_eq!(elide(s, 0, s.find("thm").unwrap()), "…Bright_v3.nam");
    }

    #[test]
    fn non_latin_names_keep_both_ends() {
        let s = "吉他🎸录音室主音轨道02";
        assert_eq!(
            elide(s, "吉他🎸".len(), s.find("主").unwrap()),
            "吉他🎸…主音轨道02"
        );
    }

    #[test]
    fn line_breaks_cannot_create_extra_rows() {
        assert_eq!(single_line("A\rB\nC".into()).as_ref(), "A B C");
    }
}
