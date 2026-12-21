use crate::{theme::*, Icon};
use gpui::{
    div, prelude::*, px, rgb, App, ClickEvent, Div, ElementId, FontWeight, SharedString, Stateful,
    Window,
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
    Icon(Icon),
    Leading(Icon, SharedString),
    Trailing(SharedString, Icon),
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
    let color = if enabled { tint } else { SOFT };
    let base = row()
        .id(id)
        .flex_shrink_0()
        .justify_center()
        .h(px(BUTTON_HEIGHT))
        .gap(px(6.))
        .rounded(px(CONTROL_RADIUS))
        .bg(rgb(TILE));
    let caption = |text: SharedString| strong(text, BODY, color);
    let control = match label.into() {
        ButtonLabel::Text(text) => base.px_3().child(caption(text)),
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
    row()
        .id(id)
        .w(px(38.))
        .h(px(22.))
        .rounded_full()
        .px(px(3.))
        .flex_shrink_0()
        .when(checked, |s| s.justify_end())
        .bg(rgb(if checked { tint } else { EDGE }))
        .cursor_pointer()
        .child(
            div()
                .size(px(16.))
                .rounded_full()
                .bg(rgb(if checked { BG } else { DIM })),
        )
        .on_click(move |_, w, cx| {
            cx.stop_propagation();
            change(&!checked, w, cx)
        })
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
        .bg(rgb(TILE))
        .rounded(px(CONTROL_RADIUS))
        .h(px(BUTTON_HEIGHT))
        .px_3()
        .child(
            strong(
                choices.get(selected).copied().unwrap_or("—").to_owned(),
                BODY,
                FG,
            )
            .truncate(),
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
                .child(label(
                    text.to_owned(),
                    BODY,
                    if i == selected { GOLD } else { FG },
                ))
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
