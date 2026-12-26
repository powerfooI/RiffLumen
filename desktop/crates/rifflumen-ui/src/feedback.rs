//! Transient feedback and actions over a view.
use crate::{button, col, label, row, strong, theme::*, Icon};
use gpui::{
    anchored, deferred, div, prelude::*, px, rgb, AnyView, App, Context, Div, Pixels, Point,
    SharedString, Window,
};

struct Hint(SharedString, Option<&'static str>);
impl Render for Hint {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        surface()
            .flex_row()
            .items_center()
            .gap_2()
            .px_3()
            .py_2()
            .max_w(px(480.))
            .child(
                div()
                    .min_w_0()
                    .text_size(px(BODY))
                    .text_color(rgb(FG))
                    .child(self.0.clone()),
            )
            .when_some(self.1, |v, key| v.child(crate::keycap(key)))
    }
}
pub fn tooltip(
    text: impl Into<SharedString>,
) -> impl Fn(&mut Window, &mut App) -> AnyView + 'static {
    let text = text.into();
    move |_, cx| cx.new(|_| Hint(text.clone(), None)).into()
}
pub fn shortcut_tooltip(
    text: impl Into<SharedString>,
    key: &'static str,
) -> impl Fn(&mut Window, &mut App) -> AnyView + 'static {
    let text = text.into();
    move |_, cx| cx.new(|_| Hint(text.clone(), Some(key))).into()
}
fn surface() -> Div {
    col()
        .bg(rgb(SURFACE))
        .rounded_lg()
        .border_1()
        .border_color(rgb(EDGE))
        .shadow_lg()
}
pub fn toast(
    text: impl Into<SharedString>,
    error: bool,
    close: impl Fn(&gpui::ClickEvent, &mut Window, &mut App) + 'static,
) -> impl IntoElement {
    let tint = if error { RED } else { MINT };
    surface()
        .absolute()
        .bottom(px(88.))
        .right(px(22.))
        .max_w(px(620.))
        .occlude()
        .child(
            row()
                .gap_3()
                .px_4()
                .py_3()
                .child(strong(if error { "!" } else { "✓" }, TITLE, tint))
                .child(
                    div()
                        .min_w_0()
                        .text_size(px(BODY))
                        .text_color(rgb(FG))
                        .child(text.into()),
                )
                .child(
                    button("close-toast", Icon::Close, DIM, true, close)
                        .size(px(26.))
                        .bg(rgb(SURFACE)),
                ),
        )
}

/// Use a pointer position for a context click, or None to align the menu's
/// top right corner with its parent. The owner handles Escape and selection.
pub fn context_menu(
    position: Option<Point<Pixels>>,
    content: Div,
    dismiss: impl Fn(&gpui::MouseDownEvent, &mut Window, &mut App) + 'static,
) -> impl IntoElement {
    let popup = match position {
        Some(point) => anchored().position(point),
        None => anchored().anchor(gpui::Corner::TopRight),
    };
    anchored_menu(popup, content, dismiss)
}

/// Share the same surface and dismissal behavior for menus above and below a button.
pub fn anchored_menu(
    popup: gpui::Anchored,
    content: Div,
    dismiss: impl Fn(&gpui::MouseDownEvent, &mut Window, &mut App) + 'static,
) -> impl IntoElement {
    deferred(
        popup.snap_to_window_with_margin(px(GAP)).child(
            surface()
                .id("popup-menu")
                .w(px(218.))
                .p_1()
                .occlude()
                .on_mouse_down_out(dismiss)
                .child(content),
        ),
    )
    .with_priority(2)
}

pub fn menu_item(
    id: impl Into<gpui::ElementId>,
    title: impl Into<SharedString>,
    hint: impl Into<SharedString>,
    enabled: bool,
    destructive: bool,
    click: impl Fn(&gpui::ClickEvent, &mut Window, &mut App) + 'static,
) -> impl IntoElement {
    let hint = hint.into();
    row()
        .id(id)
        .h(px(34.))
        .px_3()
        .gap_3()
        .justify_between()
        .rounded(px(CONTROL_RADIUS))
        .child(label(title, BODY, if destructive { RED } else { FG }))
        .when(!hint.is_empty(), |v| {
            v.child(crate::keycap(hint).bg(rgb(WELL)))
        })
        .when(!enabled, |s| s.opacity(0.4))
        .when(enabled, |s| {
            s.cursor_pointer()
                .hover(|s| s.bg(rgb(HOVER)))
                .on_click(move |e, w, cx| {
                    cx.stop_propagation();
                    click(e, w, cx)
                })
        })
}

/// A confirmation or single-field dialog. The owner supplies localized text,
/// holds the input entity across renders, and handles validation and focus.
pub struct Prompt<'a> {
    pub title: &'a str,
    pub hint: &'a str,
    pub input: Option<gpui::Entity<crate::TextInput>>,
    pub error: &'a str,
    pub cancel: &'static str,
    pub confirm: &'static str,
    pub destructive: bool,
}
impl Prompt<'_> {
    pub fn panel(
        self,
        cancel: impl Fn(&gpui::ClickEvent, &mut Window, &mut App) + 'static,
        submit: impl Fn(&gpui::ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Div {
        crate::dialog(
            crate::dialog_panel()
                .child(strong(self.title.to_owned(), 18., FG).truncate())
                .when(!self.hint.is_empty(), |s| {
                    s.child(gpui::div().text_color(rgb(DIM)).child(self.hint.to_owned()))
                })
                .when_some(self.input, |s, input| s.child(input))
                .when(!self.error.is_empty(), |s| {
                    s.child(
                        gpui::div()
                            .text_size(px(BODY))
                            .text_color(rgb(RED))
                            .child(self.error.to_owned()),
                    )
                })
                .child(
                    row()
                        .justify_end()
                        .gap_2()
                        .child(crate::button(
                            "cancel",
                            crate::shortcut(self.cancel, "Esc"),
                            DIM,
                            true,
                            cancel,
                        ))
                        .child(
                            crate::button(
                                "submit",
                                crate::shortcut(self.confirm, "Enter"),
                                if self.destructive { RED } else { GOLD },
                                true,
                                submit,
                            )
                            .bg(rgb(if self.destructive {
                                DANGER_BG
                            } else {
                                WARM
                            })),
                        ),
                ),
        )
    }
}
