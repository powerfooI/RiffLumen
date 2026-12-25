//! The device picker keeps keyboard focus separate from the live audio route.
use super::*;
use crate::rig::Rig;
use gpui::{rgba, KeyDownEvent, ScrollHandle};
use rifflumen::{
    audio::Endpoint,
    session::{default_channel, Selection, Session},
};

const COLUMNS: usize = 4;
const PANEL_WIDTH: f32 = 528.;
// The list and card each have an inset and a one-pixel border on either side.
const CONTENT_WIDTH: f32 = PANEL_WIDTH - 4. * (INSET + 1.);
const CELL_WIDTH: f32 = (CONTENT_WIDTH + GAP) / COLUMNS as f32 - GAP;
const MARK: f32 = 18.;
const SPACING: f32 = 12.;

pub(super) fn endpoints(session: &Session, input: bool) -> (&[Endpoint], &Selection) {
    if input {
        (session.inputs(), session.input())
    } else {
        (session.outputs(), session.output())
    }
}

fn channel_count(input: bool, channels: usize) -> usize {
    if input {
        channels
    } else {
        channels.div_ceil(2)
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
struct Route {
    device: usize,
    channel: usize,
}

impl Route {
    fn selected(sel: &Selection) -> Self {
        Self {
            device: sel.index,
            channel: sel.channel,
        }
    }

    fn step(
        self,
        key: &str,
        device_count: usize,
        choices: usize,
        preferred: impl Fn(usize) -> Self,
    ) -> Self {
        match key {
            "up" if self.device > 0 => preferred(self.device - 1),
            "down" if self.device + 1 < device_count => preferred(self.device + 1),
            "left" if self.channel > 0 => Self {
                channel: self.channel - 1,
                ..self
            },
            "right" if self.channel + 1 < choices => Self {
                channel: self.channel + 1,
                ..self
            },
            _ => self,
        }
    }

    fn row(self, input: bool, devices: &[Endpoint]) -> usize {
        let before: usize = devices
            .iter()
            .take(self.device)
            .map(|d| channel_count(input, d.channels).div_ceil(COLUMNS))
            .sum();
        before + self.channel / COLUMNS
    }
}

pub(crate) struct DevicePicker {
    input: bool,
    focus: Option<Route>,
    scroll: ScrollHandle,
}

impl Studio {
    fn choose_route(&mut self, route: Route, cx: &mut Context<Self>) {
        if let Some(picker) = self.device_picker.take() {
            self.apply(Action::Route(picker.input, route.device, route.channel), cx);
        }
    }

    fn close_devices(&mut self, cx: &mut Context<Self>) {
        self.device_picker = None;
        cx.notify();
    }

    pub(crate) fn device_keys(&mut self, e: &KeyDownEvent, cx: &mut Context<Self>) -> bool {
        let Some(picker) = &mut self.device_picker else {
            return false;
        };
        let (devices, sel) = endpoints(&self.rig.session, picker.input);
        let mut route = picker.focus.unwrap_or_else(|| Route::selected(sel));
        if route.device >= devices.len() {
            route = picker.preferred(0, devices, sel);
        }
        match e.keystroke.key.as_str() {
            "escape" => self.close_devices(cx),
            _ if devices.is_empty() => {}
            "enter" if !e.is_held => self.choose_route(route, cx),
            key @ ("up" | "down" | "left" | "right") => {
                let count = channel_count(picker.input, devices[route.device].channels);
                let route = route.step(key, devices.len(), count, |device| {
                    picker.preferred(device, devices, sel)
                });
                picker
                    .scroll
                    .scroll_to_item(route.row(picker.input, devices));
                picker.focus = Some(route);
                cx.notify();
            }
            _ => {}
        }
        true
    }
}

impl DevicePicker {
    pub(super) fn new(session: &Session, input: bool) -> Self {
        let (devices, sel) = endpoints(session, input);
        let scroll = ScrollHandle::new();
        scroll.scroll_to_item(Route::selected(sel).row(input, devices));
        Self {
            input,
            focus: None,
            scroll,
        }
    }

    fn accent(&self) -> u32 {
        if self.input {
            MINT
        } else {
            BLUE
        }
    }

    // A click on the device name uses its normal default. Keep a manually
    // selected channel when returning to the current device.
    fn preferred(&self, device: usize, devices: &[Endpoint], sel: &Selection) -> Route {
        let channel = if device == sel.index {
            sel.channel
        } else if self.input {
            default_channel(devices.get(device))
        } else {
            0
        };
        Route { device, channel }
    }

    pub(super) fn dialog(&self, r: &Rig, cx: &mut Context<Studio>) -> Div {
        let (devices, sel) = endpoints(&r.session, self.input);
        ui::dialog(
            ui::dialog_panel()
                .p_0()
                .gap_0()
                .w(px(PANEL_WIDTH))
                .max_h(px(560.))
                .overflow_hidden()
                .shadow_xl()
                .on_mouse_down_out(cx.listener(|s, _, _, cx| s.close_devices(cx)))
                .child(self.header(r, devices.len(), cx))
                .child(ui::divider())
                .child(self.list(r, devices, sel, cx))
                .child(ui::divider())
                .child(Self::footer(r, !devices.is_empty())),
        )
    }

    fn header(&self, r: &Rig, count: usize, cx: &mut Context<Studio>) -> Div {
        let (icon, title) = if self.input {
            (Icon::Input, r.text("Audio input", "音频输入"))
        } else {
            (Icon::Speaker, r.text("Audio output", "音频输出"))
        };
        row()
            .flex_shrink_0()
            .px_5()
            .h(px(70.))
            .gap_3()
            .child(ui::emblem(icon, self.accent()))
            .child(strong(title, 18., FG))
            .child(label(
                match r.language {
                    Language::Chinese => format!("{count} 台设备"),
                    _ if count == 1 => "1 device".to_owned(),
                    _ => format!("{count} devices"),
                },
                13.,
                DIM,
            ))
            .child(div().flex_1())
            .child(
                ui::button(
                    "close-devices",
                    Icon::Close,
                    DIM,
                    true,
                    cx.listener(|s, _, _, cx| s.close_devices(cx)),
                )
                .bg(rgb(SURFACE))
                .tooltip(ui::shortcut_tooltip(r.text("Close", "关闭"), "Esc")),
            )
    }

    fn footer(r: &Rig, has_devices: bool) -> Div {
        let hint = |key: &'static str, text| {
            row()
                .gap_2()
                .child(ui::keycap(key).text_size(px(11.)).text_color(rgb(SILVER)))
                .child(label(text, 12., DIM))
        };
        row()
            .flex_shrink_0()
            .px_5()
            .h(px(50.))
            .gap_5()
            .when(has_devices, |s| {
                s.child(hint("↑↓", r.text("Device", "设备")))
                    .child(hint("←→", r.text("Channel", "通道")))
                    .child(hint("Enter", r.text("Select", "选择")))
            })
            .child(div().flex_1())
            .child(hint("Esc", r.text("Cancel", "取消")))
    }

    fn device_name(&self, r: &Rig, endpoint: &Endpoint, active: bool, pending: bool) -> Div {
        let accent = self.accent();
        let n = channel_count(self.input, endpoint.channels);
        let description = match (self.input, endpoint.channels) {
            _ if active && pending => r.text("Switching…", "切换中…").to_owned(),
            (_, 1) => r.text("Mono", "单声道").to_owned(),
            (false, 2) => r.text("Stereo", "立体声").to_owned(),
            (_, n) if matches!(r.language, Language::Chinese) => format!("{n} 个通道"),
            (_, n) => format!("{n} channels"),
        };
        let indicator = row()
            .size(px(MARK))
            .flex_shrink_0()
            .justify_center()
            .rounded_full()
            .border_1()
            .border_color(rgb(if active { accent } else { WIRE }))
            .when(active, |s| s.bg(rgb(accent)).child(Icon::Check.draw(BG)));
        // Give the text a definite measure so that GPUI elides the name before
        // the first inline channel button, even on the initial scroll layout.
        let inline = if n <= 2 {
            n as f32 * (CELL_WIDTH + GAP) - GAP + SPACING
        } else {
            0.
        };
        let width = CONTENT_WIDTH - MARK - SPACING - inline;
        let title = ui::name(endpoint.name.clone(), 14., if active { accent } else { FG })
            .font_weight(gpui::FontWeight::SEMIBOLD)
            .w(px(width))
            .id("device-name")
            .tooltip(ui::tooltip(endpoint.name.clone()));
        row()
            .gap(px(SPACING))
            .child(indicator)
            .child(
                col()
                    .gap_1()
                    .child(title)
                    .child(label(description, 12., DIM)),
            )
    }

    fn list(
        &self,
        r: &Rig,
        devices: &[Endpoint],
        sel: &Selection,
        cx: &mut Context<Studio>,
    ) -> Stateful<Div> {
        let mut list = col()
            .id("audio-devices")
            .min_h_0()
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .px_4()
            .py_2()
            .bg(rgb(RECESSED));
        if devices.is_empty() {
            list = list.child(
                col()
                    .items_center()
                    .py_6()
                    .gap_2()
                    .child(strong(r.language.no_device(), 15., FG))
                    .child(label(
                        r.text(
                            "Connect a device and reopen RiffLumen.",
                            "连接音频设备后，重新打开 RiffLumen。",
                        ),
                        13.,
                        DIM,
                    )),
            );
        }
        for (device, endpoint) in devices.iter().enumerate() {
            let n = channel_count(self.input, endpoint.channels);
            let preferred = self.preferred(device, devices, sel);
            let active = device == sel.index;
            let accent = self.accent();
            // Use a scroll item per grid row so even devices taller than the
            // viewport can reveal the selected channel on open and key presses.
            for start in (0..n).step_by(COLUMNS) {
                let first = start == 0;
                let last = start + COLUMNS >= n;
                let compact = n <= 2;
                let mut channels = row().gap_2().flex_shrink_0();
                for channel in start..(start + COLUMNS).min(n) {
                    let route = Route { device, channel };
                    channels = channels.child(self.channel(
                        route,
                        endpoint.channels,
                        route == Route::selected(sel),
                        cx,
                    ));
                }
                let card = div()
                    .w_full()
                    .flex()
                    .gap(px(SPACING))
                    .px_4()
                    .when(compact, |s| s.flex_row().items_center())
                    .when(!compact, |s| s.flex_col())
                    .when(first, |s| s.pt_3().rounded_t_lg().border_t_1())
                    .when(last, |s| s.pb_3().rounded_b_lg().border_b_1())
                    .when(!last, |s| s.pb_2())
                    .border_x_1()
                    .bg(if active {
                        rgba((accent << 8) | 0x10)
                    } else {
                        rgb(RAISED)
                    })
                    .border_color(if active {
                        rgba((accent << 8) | 0x55)
                    } else {
                        rgb(LINE)
                    })
                    .id(("audio-device-row", device * 65536 + start))
                    .when(first, |s| {
                        let name = self
                            .device_name(r, endpoint, active, sel.pending())
                            .id("device-target")
                            .when(!compact, |name| {
                                name.cursor_pointer().on_click(
                                    cx.listener(move |s, _, _, cx| s.choose_route(preferred, cx)),
                                )
                            });
                        s.child(name)
                    })
                    .when(compact, |s| {
                        s.cursor_pointer()
                            .hover(|s| s.bg(rgb(TILE)))
                            .on_click(cx.listener(move |s, _, _, cx| s.choose_route(preferred, cx)))
                    })
                    .child(channels);
                list = list.child(
                    col()
                        .flex_shrink_0()
                        .when(first, |s| s.pt_1())
                        .when(last, |s| s.pb_1())
                        .child(card),
                );
            }
        }
        list
    }

    fn channel(
        &self,
        route: Route,
        channels: usize,
        selected: bool,
        cx: &mut Context<Studio>,
    ) -> Stateful<Div> {
        let accent = self.accent();
        let focused = self.focus == Some(route);
        row()
            .id(("audio-channel", route.device * 65536 + route.channel))
            .h(px(32.))
            .w(px(CELL_WIDTH))
            .flex_shrink_0()
            .justify_center()
            .rounded_md()
            .border_1()
            .cursor_pointer()
            .border_color(rgb(if focused {
                FG
            } else if selected {
                accent
            } else {
                EDGE
            }))
            .bg(rgb(if selected {
                accent
            } else if focused {
                HOVER
            } else {
                TILE
            }))
            .hover(move |s| {
                s.bg(rgb(if selected { accent } else { HOVER }))
                    .border_color(rgb(accent))
            })
            .active(|s| s.opacity(0.8))
            .child(mono(
                monitor::channel_label(self.input, route.channel, channels),
                13.,
                if selected { BG } else { SILVER },
            ))
            .on_click(cx.listener(move |s, _, _, cx| {
                cx.stop_propagation();
                s.choose_route(route, cx);
            }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn input_channels_and_output_pairs_match_the_header() {
        let labels = |input, channels| {
            (0..channel_count(input, channels))
                .map(|i| monitor::channel_label(input, i, channels))
                .collect::<Vec<_>>()
        };
        assert!(labels(true, 0).is_empty());
        assert_eq!(labels(true, 2), ["CH 01", "CH 02"]);
        assert_eq!(labels(true, 8)[6], "CH 07");
        assert_eq!(labels(false, 5), ["CH 01–02", "CH 03–04", "CH 05"]);
        assert_eq!(labels(false, 8)[3], "CH 07–08");
    }

    #[test]
    fn keyboard_focus_stays_in_range_and_returns_to_the_device_preference() {
        let first = Route {
            device: 0,
            channel: 6,
        };
        let second = Route {
            device: 1,
            channel: 0,
        };
        let step =
            |route: Route, key| route.step(key, 2, [8, 1][route.device], |d| [first, second][d]);
        assert_eq!(step(first, "up"), first);
        let last = step(first, "right");
        assert_eq!(last.channel, 7);
        assert_eq!(step(last, "right"), last);
        assert_eq!(step(last, "left"), first);
        assert_eq!(step(last, "down"), second);
        assert_eq!(step(second, "down"), second);
        assert_eq!(step(second, "left"), second);
        assert_eq!(step(second, "right"), second);
        assert_eq!(step(second, "up"), first);
    }
}
