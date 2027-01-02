//! Standalone interactive gallery. Every value is local demonstration data.
use gpui::{
    div, prelude::*, px, rgb, size, App, Application, Bounds, Context, Div, FocusHandle,
    KeyDownEvent, Window, WindowBounds, WindowOptions,
};
use rifflumen_ui::{theme::*, *};
use std::sync::Arc;

const ACCENTS: [u32; 4] = [GOLD, MINT, BLUE, LILAC];
const DEFAULTS: [[i16; 4]; 4] = [
    [42, 55, 62, 80],
    [68, 47, 60, 76],
    [35, 58, 48, 90],
    [32, 60, 45, 24],
];
const CHANNELS: [i16; 3] = [-14, -6, -22];

struct Gallery {
    focus: FocusHandle,
    zh: bool,
    palette: usize,
    menu: bool,
    confirm: bool,
    context: Option<gpui::Point<gpui::Pixels>>,
    edit: Option<(usize, gpui::Entity<TextInput>)>,
    invalid: bool,
    reset_notice: bool,
    selected: usize,
    enabled: [bool; 4],
    dials: [[i16; 4]; 4],
    levels: [i16; 3],
    position: i16,
    peaks: Arc<[f32]>,
    cents: i16,
    pitch: bool,
}

fn panel() -> Div {
    col()
        .w_full()
        .bg(rgb(SURFACE))
        .border_1()
        .border_color(rgb(EDGE))
        .rounded_xl()
        .px_5()
        .py_4()
        .gap_3()
}

fn heading(title: &'static str) -> Div {
    row()
        .h(px(32.))
        .justify_between()
        .child(strong(title, TITLE, FG))
}

impl Gallery {
    fn new(focus: FocusHandle, zh: bool) -> Self {
        let peaks = (0..512)
            .map(|i| {
                // A synthetic envelope with repeating attacks, for previewing the playhead.
                let beat = (i % 64) as f32 / 64.;
                let attack = if i % 64 < 4 {
                    beat * 16.
                } else {
                    (-2.6 * beat).exp()
                };
                let t = i as f32;
                0.06 + attack * (0.56 + 0.22 * (t * 3.7).sin() + 0.12 * (t * 0.73).cos())
            })
            .collect();
        Self {
            focus,
            zh,
            peaks,
            palette: 0,
            menu: false,
            confirm: false,
            context: None,
            edit: None,
            invalid: false,
            reset_notice: false,
            selected: 1,
            enabled: [true, true, true, false],
            dials: DEFAULTS,
            levels: CHANNELS,
            position: 42,
            cents: -12,
            pitch: true,
        }
    }
    fn text(&self, en: &'static str, zh: &'static str) -> &'static str {
        if self.zh {
            zh
        } else {
            en
        }
    }
    fn accent(&self) -> u32 {
        ACCENTS[self.palette]
    }

    fn header(&self, cx: &mut Context<Self>) -> Div {
        let names = if self.zh {
            ["琥珀", "薄荷", "天蓝", "丁香"]
        } else {
            ["Amber", "Mint", "Blue", "Lilac"]
        };
        row()
            .w_full()
            .h(px(72.))
            .px_6()
            .gap_3()
            .bg(rgb(SURFACE))
            .border_b_1()
            .border_color(rgb(EDGE))
            .child(logo())
            .child(strong("RiffLumen", 21., FG))
            .child(label(self.text("Component gallery", "组件预览"), 18., DIM))
            .child(div().flex_1())
            .child(div().size(px(10.)).bg(rgb(self.accent())).rounded_full())
            .child(
                dropdown(
                    "accent",
                    &names,
                    self.palette,
                    self.menu,
                    cx.listener(|s, event, _, cx| {
                        s.menu = matches!(event, MenuEvent::Open);
                        if let MenuEvent::Select(i) = event {
                            s.palette = *i
                        }
                        cx.notify();
                    }),
                )
                .w(px(108.)),
            )
            .child(button(
                "language",
                self.text("中文", "English"),
                DIM,
                true,
                cx.listener(|s, _, _, cx| {
                    s.zh = !s.zh;
                    cx.notify();
                }),
            ))
            .child(button(
                "reset",
                self.text("Reset all", "全部重置"),
                FG,
                true,
                cx.listener(|s, _, _, cx| {
                    s.menu = false;
                    s.confirm = true;
                    cx.notify();
                }),
            ))
    }

    fn pedals(&self, cx: &mut Context<Self>) -> Div {
        let i = self.selected;
        let accent = self.accent();
        let items = [
            (
                "Green Drive",
                "DRV",
                PedalShape::Stomp,
                0x6fda93,
                ["Drive", "Tone", "Level", "Mix"],
            ),
            (
                "Brit 2204",
                "AMP",
                PedalShape::Amp,
                accent,
                ["Gain", "Bass", "Middle", "Treble"],
            ),
            (
                "V30 4x12",
                "CAB",
                PedalShape::Cabinet,
                0xe2bf87,
                ["Low cut", "High cut", "Room", "Mix"],
            ),
            (
                "Magic Wah",
                "FLT",
                PedalShape::Expression,
                BLUE,
                ["Range", "Peak", "Position", "Mix"],
            ),
        ];
        let mut chain = row().w_full().justify_center().py_3();
        for (j, (name, category, shape, tint, _)) in items.iter().copied().enumerate() {
            if j > 0 {
                chain = chain.child(div().h(px(2.)).bg(rgb(EDGE)).flex_1().max_w(px(34.)))
            }
            chain = chain.child(
                Pedal {
                    title: name.into(),
                    category: category.into(),
                    shape,
                    tint,
                    enabled: self.enabled[j],
                    selected: i == j,
                }
                .tile(
                    ("pedal", j),
                    false,
                    false,
                    cx.listener(move |s, _, _, cx| {
                        s.enabled[j] = !s.enabled[j];
                        cx.notify()
                    }),
                )
                .on_mouse_down(
                    gpui::MouseButton::Right,
                    cx.listener(move |s, e: &gpui::MouseDownEvent, _, cx| {
                        s.selected = j;
                        s.context = Some(e.position);
                        cx.notify();
                    }),
                )
                .on_click(cx.listener(move |s, _, _, cx| {
                    s.selected = j;
                    cx.notify()
                })),
            );
        }
        let mut knobs = row().w_full().flex_1();
        for (j, &v) in self.dials[i].iter().enumerate() {
            knobs = knobs.child(
                knob(("dial", i * 4 + j))
                    .label(items[i].4[j])
                    .value(v)
                    .display(format!("{v} %"))
                    .default_value(DEFAULTS[i][j])
                    .accent(items[i].3)
                    .disabled(!self.enabled[i])
                    .hint(self.text("Click the number to type a value", "点击数值可直接输入"))
                    .on_edit(cx.listener(move |s, _, w, cx| {
                        s.invalid = false;
                        s.edit = Some((
                            j,
                            cx.new(|cx| TextInput::new(s.dials[i][j].to_string(), w, cx)),
                        ));
                        cx.notify();
                    }))
                    .on_change(cx.listener(move |s, &v, _, cx| {
                        s.dials[i][j] = v;
                        cx.notify()
                    })),
            );
        }
        panel()
            .flex_1()
            .child(
                heading(self.text("Effects", "效果器")).child(
                    row()
                        .gap_2()
                        .child(label(
                            if self.enabled[i] {
                                self.text("Enabled", "已启用")
                            } else {
                                self.text("Bypassed", "已旁通")
                            },
                            BODY,
                            DIM,
                        ))
                        .child(switch(
                            "enabled",
                            self.enabled[i],
                            MINT,
                            cx.listener(move |s, &v, _, cx| {
                                s.enabled[i] = v;
                                cx.notify()
                            }),
                        )),
                ),
            )
            .child(chain)
            .child(div().h(px(1.)).bg(rgb(EDGE)))
            .child(knobs)
            .child(row().justify_center().child(label(
                self.text(
                    "Drag vertically to adjust. Double-click to reset.",
                    "上下拖动旋钮调节数值，双击恢复默认值",
                ),
                12.,
                DIM,
            )))
    }

    fn mixer(&self, cx: &mut Context<Self>) -> Div {
        let names = ["A", "B", "FX"];
        let mut tracks = row().flex_1().justify_around().py_2();
        let mut meters = col().gap_2();
        for (i, &name) in names.iter().enumerate() {
            let value = self.levels[i];
            tracks = tracks.child(
                fader(("channel", i))
                    .label(name)
                    .range(-60..=0)
                    .value(value)
                    .default_value(CHANNELS[i])
                    .display(format!("{value} dB"))
                    .accent([MINT, BLUE, LILAC][i])
                    .on_change(cx.listener(move |s, &v, _, cx| {
                        s.levels[i] = v;
                        cx.notify()
                    })),
            );
            let linear = if value == -60 {
                0.
            } else {
                10f32.powf(value as f32 / 20.)
            };
            meters = meters.child(level_meter(name, linear, false));
        }
        panel()
            .flex_1()
            .child(
                heading(self.text("Faders & meters", "推子与电平表")).child(button(
                    "unity",
                    self.text("Reset", "重置"),
                    DIM,
                    self.levels != CHANNELS,
                    cx.listener(|s, _, _, cx| {
                        s.levels = CHANNELS;
                        cx.notify()
                    }),
                )),
            )
            .child(tracks)
            .child(meters)
    }

    fn wave(&self, cx: &mut Context<Self>) -> Div {
        let pos = self.position;
        panel()
            .h(px(242.))
            .justify_between()
            .child(
                heading(self.text("Waveform", "波形"))
                    .child(mono(format!("{:.2} s", f32::from(pos) * 0.08), 12., FG))
                    .child(
                        row()
                            .gap_1()
                            .child(Icon::Clock.draw(DIM))
                            .child(mono("8.00 s", 12., DIM)),
                    ),
            )
            .child(waveform(
                self.peaks.clone(),
                f32::from(pos) / 100.,
                self.accent(),
            ))
            .child(
                slider("position")
                    .label(self.text("Playhead", "播放位置"))
                    .value(pos)
                    .display(format!("{pos} %"))
                    .default_value(42)
                    .accent(self.accent())
                    .on_change(cx.listener(|s, &pos, _, cx| {
                        s.position = pos;
                        cx.notify()
                    })),
            )
    }

    fn tuning(&self, cx: &mut Context<Self>) -> Div {
        let note = self.pitch.then(|| Pitch {
            name: "A2".into(),
            hz: 110. * 2f32.powf(f32::from(self.cents) / 1200.),
            cents: f32::from(self.cents),
        });
        let status = match note.as_ref().map(Pitch::tuning) {
            Some(Tuning::Flat) => self.text("Flat", "偏低"),
            Some(Tuning::Sharp) => self.text("Sharp", "偏高"),
            Some(Tuning::Center) => self.text("In tune", "音准居中"),
            None => self.text("Idle", "空闲"),
        };
        panel()
            .h(px(242.))
            .child(
                heading(self.text("Chromatic tuner", "半音调音器")).child(
                    row()
                        .gap_2()
                        .child(label(self.text("Show note", "显示音高"), BODY, DIM))
                        .child(switch(
                            "pitch",
                            self.pitch,
                            MINT,
                            cx.listener(|s, &v, _, cx| {
                                s.pitch = v;
                                cx.notify()
                            }),
                        )),
                ),
            )
            .child(tuner(note, status))
            .child(
                slider("cents")
                    .label(self.text("Pitch offset", "音高偏差"))
                    .range(-50..=50)
                    .value(self.cents)
                    .default_value(0)
                    .accent(self.accent())
                    .disabled(!self.pitch)
                    .display(format!("{:+} cents", self.cents))
                    .on_change(cx.listener(|s, &v, _, cx| {
                        s.cents = v;
                        cx.notify()
                    })),
            )
    }

    fn close_edit(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.edit = None;
        self.focus.focus(w);
        cx.notify();
    }

    fn accept_edit(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let Some((j, input)) = &self.edit else { return };
        if let Some(v) = input
            .read(cx)
            .value()
            .trim()
            .parse::<i16>()
            .ok()
            .filter(|v| (0..=100).contains(v))
        {
            self.dials[self.selected][*j] = v;
            self.close_edit(w, cx);
        } else {
            self.invalid = true;
            cx.notify();
        }
    }

    fn edit_dialog(&self, input: gpui::Entity<TextInput>, cx: &mut Context<Self>) -> Div {
        Prompt {
            title: self.text("Value", "数值"),
            hint: "0 – 100 %",
            input: Some(input),
            error: if self.invalid {
                self.text(
                    "Enter an integer from 0 to 100.",
                    "请输入 0 到 100 之间的整数。",
                )
            } else {
                ""
            },
            cancel: self.text("Cancel", "取消"),
            confirm: self.text("Apply", "应用"),
            destructive: false,
        }
        .panel(
            cx.listener(|s, _, w, cx| s.close_edit(w, cx)),
            cx.listener(|s, _, w, cx| s.accept_edit(w, cx)),
        )
    }

    fn confirmation(&self, cx: &mut Context<Self>) -> Div {
        Prompt {
            title: self.text("Reset all controls?", "重置所有控件？"),
            hint: self.text(
                "This only affects this preview window.",
                "仅重置此预览窗口中的设置。",
            ),
            input: None,
            error: "",
            cancel: self.text("Cancel", "取消"),
            confirm: self.text("Reset", "重置"),
            destructive: true,
        }
        .panel(
            cx.listener(|s, _, _, cx| {
                s.confirm = false;
                cx.notify();
            }),
            cx.listener(|s, _, _, cx| {
                *s = Self::new(s.focus.clone(), s.zh);
                cx.notify();
            }),
        )
    }
}

impl Render for Gallery {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        col()
            .size_full()
            .relative()
            .bg(rgb(BG))
            .text_color(rgb(FG))
            .text_size(px(14.))
            .track_focus(&self.focus)
            .on_key_down(cx.listener(|s, e: &KeyDownEvent, w, cx| {
                let key = e.keystroke.key.as_str();
                if e.keystroke.modifiers.platform && matches!(key, "q" | "w") {
                    w.remove_window()
                }
                if let Some((_, input)) = &s.edit {
                    if !input.read(cx).composing() {
                        match key {
                            "escape" => s.close_edit(w, cx),
                            "enter" => s.accept_edit(w, cx),
                            _ => {}
                        }
                    }
                    return;
                }
                if key == "escape" {
                    s.context = None;
                    s.reset_notice = false;
                    s.menu = false;
                    s.confirm = false;
                    cx.notify()
                }
                if key == "f6" {
                    s.zh = !s.zh;
                    cx.notify()
                }
            }))
            .child(self.header(cx))
            .child(
                row()
                    .w_full()
                    .flex_1()
                    .min_h_0()
                    .px_6()
                    .pt_5()
                    .gap_5()
                    .child(
                        col()
                            .h_full()
                            .flex_1()
                            .min_w_0()
                            .gap_5()
                            .child(self.pedals(cx))
                            .child(self.wave(cx)),
                    )
                    .child(
                        col()
                            .h_full()
                            .w(gpui::relative(0.41))
                            .gap_5()
                            .child(self.mixer(cx))
                            .child(self.tuning(cx)),
                    ),
            )
            .child(
                row()
                    .h(px(43.))
                    .px_6()
                    .justify_between()
                    .child(
                        row()
                            .gap_2()
                            .child(div().size(px(7.)).rounded_full().bg(rgb(self.accent())))
                            .child(label(
                                self.text(
                                    "Demo values only. Audio devices are closed.",
                                    "仅使用演示数据，未打开音频设备",
                                ),
                                12.,
                                DIM,
                            )),
                    )
                    .child(mono(
                        concat!("rifflumen-ui  v", env!("CARGO_PKG_VERSION")),
                        12.,
                        SOFT,
                    )),
            )
            .when(self.reset_notice, |s| {
                s.child(toast(
                    self.text("Effect reset", "效果器已重置"),
                    false,
                    cx.listener(|s, _, _, cx| {
                        s.reset_notice = false;
                        cx.notify()
                    }),
                ))
            })
            .when_some(self.context, |s, point| {
                s.child(context_menu(
                    Some(point),
                    col()
                        .child(menu_item(
                            "reset-effect",
                            self.text("Reset effect", "重置效果器"),
                            "",
                            true,
                            false,
                            cx.listener(|s, _, _, cx| {
                                s.dials[s.selected] = DEFAULTS[s.selected];
                                s.context = None;
                                s.reset_notice = true;
                                cx.notify();
                            }),
                        ))
                        .child(menu_item(
                            "dismiss",
                            self.text("Cancel", "取消"),
                            "Esc",
                            true,
                            false,
                            cx.listener(|s, _, _, cx| {
                                s.context = None;
                                cx.notify()
                            }),
                        )),
                    cx.listener(|s, _, _, cx| {
                        s.context = None;
                        cx.notify()
                    }),
                ))
            })
            .when_some(self.edit.clone(), |s, (_, input)| {
                s.child(self.edit_dialog(input, cx))
            })
            .when(self.confirm, |s| s.child(self.confirmation(cx)))
    }
}

fn main() {
    let zh = std::env::args().any(|s| s == "--zh");
    let app = Application::new().with_assets(rifflumen_ui::BrandAssets);
    app.run(move |cx: &mut App| {
        cx.on_window_closed(|cx| {
            if cx.windows().is_empty() {
                cx.quit()
            }
        })
        .detach();
        let bounds = Bounds::centered(None, size(px(1160.), px(800.)), cx);
        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                window_min_size: Some(size(px(1040.), px(744.))),
                ..Default::default()
            },
            move |window, cx| {
                window.set_window_title("RiffLumen UI");
                cx.new(|cx| {
                    let focus = cx.focus_handle();
                    focus.focus(window);
                    Gallery::new(focus, zh)
                })
            },
        )
        .expect("Open component gallery");
        cx.activate(true);
    });
}
