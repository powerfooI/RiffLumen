use crate::{theme::*, Icon};
use gpui::{
    canvas, div, point, prelude::*, px, rgb, App, ClickEvent, Div, ElementId, FontWeight,
    PathBuilder, SharedString, Stateful, Window,
};

pub fn row() -> Div {
    div().flex().flex_row().items_center()
}
pub fn col() -> Div {
    div().flex().flex_col()
}
pub fn label(t: impl Into<gpui::SharedString>, size: f32, color: u32) -> Div {
    div()
        .text_size(px(size))
        .text_color(rgb(color))
        .whitespace_nowrap()
        .child(t.into())
}
pub fn strong(t: impl Into<gpui::SharedString>, size: f32, color: u32) -> Div {
    label(t, size, color).font_weight(FontWeight::SEMIBOLD)
}
pub fn mono(t: impl Into<gpui::SharedString>, size: f32, color: u32) -> Div {
    label(t, size, color).font_family(MONO_FONT)
}

/// A button lays out the icon and caption independently of the text baseline.
pub enum ButtonLabel {
    Text(SharedString),
    /// A variable-length file or preset name, constrained by the button.
    Name(SharedString),
    Icon(Icon),
    Leading(Icon, SharedString),
    Trailing(SharedString, Icon),
    Shortcut(Option<Icon>, SharedString, &'static str),
}

/// Keep the action readable on its own. The key is a hint in the same hit target.
pub fn shortcut(title: impl Into<SharedString>, key: &'static str) -> ButtonLabel {
    ButtonLabel::Shortcut(None, title.into(), key)
}

impl<T: Into<SharedString>> From<T> for ButtonLabel {
    fn from(value: T) -> Self {
        Self::Text(value.into())
    }
}

impl From<Icon> for ButtonLabel {
    fn from(icon: Icon) -> Self {
        Self::Icon(icon)
    }
}

impl Icon {
    pub fn shortcut(self, title: impl Into<SharedString>, key: &'static str) -> ButtonLabel {
        ButtonLabel::Shortcut(Some(self), title.into(), key)
    }
    pub fn before(self, text: impl Into<SharedString>) -> ButtonLabel {
        ButtonLabel::Leading(self, text.into())
    }
    pub fn after(self, text: impl Into<SharedString>) -> ButtonLabel {
        ButtonLabel::Trailing(text.into(), self)
    }
}

/// Standalone icons have a square hit target. The entire label inherits
/// the disabled tint and disabled controls don't register pointer handlers.
pub fn button(
    id: impl Into<ElementId>,
    label: impl Into<ButtonLabel>,
    tint: u32,
    enabled: bool,
    click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    let color = if enabled { tint } else { INACTIVE };
    let base = row()
        .id(id)
        .flex_shrink_0()
        .justify_center()
        .h(px(BUTTON_HEIGHT))
        .gap(px(6.))
        .rounded(px(CONTROL_RADIUS))
        .bg(rgb(TILE));
    let caption = |text: SharedString| {
        self::label(text, BODY, color).font_weight(if tint == BG {
            FontWeight::SEMIBOLD
        } else {
            FontWeight::MEDIUM
        })
    };
    let control = match label.into() {
        ButtonLabel::Text(text) => base.px_3().child(caption(text)),
        ButtonLabel::Shortcut(icon, text, key) => base
            .px_2()
            .gap(px(5.))
            .when_some(icon, |v, icon| v.child(icon.draw(color)))
            .child(caption(text))
            .child(
                keycap(key)
                    .bg(rgb(RECESSED))
                    .when(tint == BG && enabled, |v| {
                        v.bg(gpui::rgba(0x10121622)).text_color(rgb(BG))
                    })
                    .when(!enabled, |v| v.text_color(rgb(INACTIVE))),
            ),
        ButtonLabel::Name(text) => base
            .px_2()
            .min_w_0()
            .flex_shrink()
            .child(crate::name(text, BODY, color).font_weight(FontWeight::MEDIUM)),
        ButtonLabel::Icon(icon) => base.w(px(BUTTON_HEIGHT)).child(icon.draw(color)),
        ButtonLabel::Leading(icon, text) => {
            base.px_3().child(icon.draw(color)).child(caption(text))
        }
        ButtonLabel::Trailing(text, icon) => {
            base.px_3().child(caption(text)).child(icon.draw(color))
        }
    };
    control.when(enabled, |s| {
        s.cursor_pointer()
            .hover(move |s| s.bg(rgb(if tint == BG { GOLD_HOVER } else { HOVER })))
            .active(|s| s.opacity(0.72))
            .on_click(move |e, w, cx| {
                cx.stop_propagation();
                click(e, w, cx);
            })
    })
}

pub fn switch(
    id: impl Into<ElementId>,
    checked: bool,
    tint: u32,
    change: impl Fn(&bool, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    switch_track(checked, tint)
        .id(id)
        .cursor_pointer()
        .on_click(move |_, w, cx| {
            cx.stop_propagation();
            change(&!checked, w, cx)
        })
}

/// The caption, key hint and switch form one clickable control.
pub fn shortcut_switch(
    id: impl Into<ElementId>,
    caption: impl IntoElement,
    key: &'static str,
    checked: bool,
    tint: u32,
    change: impl Fn(&bool, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    row()
        .id(id)
        .h(px(BUTTON_HEIGHT))
        .gap_2()
        .rounded_md()
        .cursor_pointer()
        .hover(|v| v.bg(rgb(TILE)))
        .child(caption)
        .child(keycap(key))
        .child(switch_track(checked, tint))
        .on_click(move |_, w, cx| {
            cx.stop_propagation();
            change(&!checked, w, cx)
        })
}

fn switch_track(checked: bool, tint: u32) -> Div {
    row()
        .w(px(34.))
        .h(px(20.))
        .rounded_full()
        .px(px(3.))
        .flex_shrink_0()
        .when(checked, |s| s.justify_end())
        .bg(rgb(if checked { tint } else { EDGE }))
        .child(
            div()
                .size(px(14.))
                .rounded_full()
                .bg(rgb(if checked { BG } else { SILVER })),
        )
}

/// Controlled menu. The owner can dismiss the list with Escape or when a modal opens.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuEvent {
    Open,
    Close,
    Select(usize),
}

pub fn dropdown(
    id: impl Into<ElementId>,
    choices: &[&str],
    selected: usize,
    expanded: bool,
    event: impl Fn(&MenuEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    let event = std::rc::Rc::new(event);
    let open = expanded && !choices.is_empty();
    let mut trigger = row()
        .id(id)
        .relative()
        .justify_between()
        .gap_3()
        .bg(rgb(WELL))
        .border_1()
        .border_color(rgb(EDGE))
        .rounded(px(CONTROL_RADIUS))
        .h(px(BUTTON_HEIGHT))
        .px_3()
        .child(
            crate::name(
                choices.get(selected).copied().unwrap_or("—").to_owned(),
                BODY,
                FG,
            )
            .font_weight(FontWeight::SEMIBOLD),
        )
        .child(Icon::vertical(open).draw(DIM));
    if choices.is_empty() {
        return trigger.opacity(0.45);
    }
    trigger = trigger.cursor_pointer().hover(|s| s.bg(rgb(HOVER)));
    if !open {
        return trigger.on_click(move |_, w, cx| event(&MenuEvent::Open, w, cx));
    }
    let close = event.clone();
    let mut list = col()
        .id("popup")
        .min_w(px(152.))
        .max_w(px(460.))
        .max_h(px(240.))
        .overflow_y_scroll()
        .bg(rgb(SURFACE))
        .p_1()
        .gap_1()
        .rounded_lg()
        .shadow_lg()
        .border_1()
        .border_color(rgb(EDGE))
        .occlude()
        .on_mouse_down_out(move |_, w, cx| close(&MenuEvent::Close, w, cx));
    for (i, &text) in choices.iter().enumerate() {
        let select = event.clone();
        list = list.child(
            row()
                .id(("item", i))
                .px_3()
                .h(px(30.))
                .flex_shrink_0()
                .rounded(px(CONTROL_RADIUS))
                .when(i == selected, |s| s.bg(rgb(TILE)))
                .hover(|s| s.bg(rgb(HOVER)))
                .cursor_pointer()
                .child(crate::name(
                    text.to_owned(),
                    BODY,
                    if i == selected { GOLD } else { FG },
                ))
                .when(text.chars().count() > 36, |v| {
                    v.tooltip(crate::tooltip(text.to_owned()))
                })
                .on_click(move |_, w, cx| {
                    cx.stop_propagation();
                    select(&MenuEvent::Select(i), w, cx)
                }),
        );
    }
    trigger.child(
        div()
            .absolute()
            .left_0()
            // Anchor at the trigger's center. Symmetric padding keeps it
            // visible when GPUI flips the list above the lower inspector.
            .top(px(BUTTON_HEIGHT * 0.5))
            .child(gpui::deferred(
                gpui::anchored().child(div().py(px(BUTTON_HEIGHT * 0.5 + 4.)).child(list)),
            )),
    )
}

pub fn dialog_panel() -> Div {
    col()
        .w(px(480.))
        .max_h(px(555.))
        .p_6()
        .gap(px(INSET))
        .bg(rgb(SURFACE))
        .border_1()
        .border_color(rgb(EDGE))
        .rounded_xl()
        .shadow_lg()
}

pub fn dialog(content: impl IntoElement) -> Div {
    row()
        .absolute()
        .inset_0()
        .justify_center()
        .bg(gpui::rgba(SCRIM))
        .occlude()
        .child(content)
}

/// Group a set of mutually exclusive choices in one recessed strip.
pub fn segments() -> Div {
    row().bg(rgb(WELL)).rounded(px(7.)).p(px(3.)).gap(px(2.))
}
pub fn panel() -> Div {
    col()
        .rounded_lg()
        .bg(rgb(SURFACE))
        .border_1()
        .border_color(rgb(LINE))
}
pub fn keycap(title: impl Into<SharedString>) -> Div {
    let title = title.into();
    let cap = row()
        .justify_center()
        .h(px(20.))
        .min_w(px(18.))
        .flex_shrink_0()
        .text_color(rgb(DIM))
        .text_size(px(11.))
        .font_weight(FontWeight::SEMIBOLD)
        .whitespace_nowrap()
        .bg(rgb(DIVIDER))
        .border_1()
        .border_color(gpui::rgba(0xffffff12))
        .rounded(px(4.))
        .px(px(4.));
    if !title.is_empty()
        && title
            .chars()
            .all(|c| matches!(c, '←' | '→' | '↑' | '↓' | '↵' | '⌫'))
    {
        return cap
            .px(px(3.))
            .gap(px(2.))
            .children(title.chars().map(key_symbol));
    }
    cap.child(title)
}

// Keep the stroke and optical center independent of the system font's
// arrow glyphs. Inherit the cap's color, including its disabled state.
fn key_symbol(key: char) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |bounds, _, window, _| {
            let origin = bounds.center();
            let xy = |x, y| origin + point(px(x), px(y));
            let mut path = PathBuilder::stroke(px(if key == '⌫' { 1.35 } else { 1.8 }));
            match key {
                '⌫' => {
                    path.move_to(xy(-6., 0.));
                    path.line_to(xy(-2.6, -4.5));
                    path.line_to(xy(5.8, -4.5));
                    path.line_to(xy(5.8, 4.5));
                    path.line_to(xy(-2.6, 4.5));
                    path.close();
                    for sign in [-1., 1.] {
                        path.move_to(xy(-0.6, -2. * sign));
                        path.line_to(xy(3.4, 2. * sign));
                    }
                }
                _ => {
                    let rotate = |x: f32, y: f32| match key {
                        '↑' => xy(y, -x),
                        '↓' => xy(-y, x),
                        '→' => xy(x, y),
                        _ => xy(-x, y),
                    };
                    let y = if key == '↵' { 1.5 } else { 0. };
                    path.move_to(rotate(-5.5, if key == '↵' { -5. } else { y }));
                    if key == '↵' {
                        path.line_to(rotate(-5.5, y));
                    }
                    path.line_to(rotate(5., y));
                    path.move_to(rotate(1., y - 4.));
                    path.line_to(rotate(5., y));
                    path.line_to(rotate(1., y + 4.));
                }
            }
            if let Ok(path) = path.build() {
                window.paint_path(path, window.text_style().color);
            }
        },
    )
    .size(px(14.))
    .flex_shrink_0()
}
pub fn divider() -> Div {
    div().h(px(1.)).w_full().flex_shrink_0().bg(rgb(LINE))
}

/// Section title and icon follow the same alignment as action buttons.
pub fn heading(icon: Icon, title: impl Into<SharedString>, accent: u32) -> Div {
    row()
        .gap_2()
        .child(icon.draw(accent))
        .child(strong(title, 15., FG))
}
pub fn emblem(icon: Icon, tint: u32) -> Div {
    row()
        .size(px(32.))
        .flex_shrink_0()
        .justify_center()
        .rounded_lg()
        .bg(gpui::rgba((tint << 8) | 0x19))
        .child(icon.draw(tint))
}
