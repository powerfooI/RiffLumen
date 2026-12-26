//! Only the playhead and beat cells redraw during normal playback.
mod files;
mod looper;
mod timeline;

use super::*;
use crate::rig::Jam;
use gpui::Entity;
use rifflumen::session::{Playback, PracticeControl};
use timeline::Timeline;

pub(crate) struct Practice {
    timeline: Entity<Timeline>,
    pub(super) beats: Entity<Beats>,
    tape: Entity<looper::TapeDisplay>,
    kit: Entity<looper::Kit>,
    mode: rifflumen::practice::looper::Mode,
    files: files::Files,
    open: bool,
    recording: bool,
    playing: bool,
    tap_flash: Option<gpui::Task<()>>,
}

impl Practice {
    pub(crate) fn new(cx: &mut Context<Studio>) -> Self {
        let timeline = cx.new(|_| Timeline::default());
        cx.subscribe(&timeline, |studio, _, &seconds, cx| {
            studio.apply(Action::PracticeCommand(Jam::Seek(seconds)), cx)
        })
        .detach();
        Self {
            timeline,
            beats: cx.new(|_| Beats::default()),
            tape: cx.new(|_| Default::default()),
            kit: cx.new(|_| Default::default()),
            mode: Default::default(),
            files: Default::default(),
            open: false,
            recording: false,
            playing: false,
            tap_flash: None,
        }
    }
}

#[derive(Default, PartialEq)]
pub(super) struct Beats {
    count: u8,
    beat: u8,
    enabled: bool,
}

impl Render for Beats {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let mut bar = row().w_full().gap_1();
        for n in 1..=self.count {
            let color = match (self.enabled, n == self.beat, n == 1) {
                (true, true, true) => GOLD,
                (true, true, _) => MINT,
                (true, _, true) => WARM,
                _ => TILE,
            };
            bar = bar.child(
                row()
                    .flex_1()
                    .h(px(21.))
                    .bg(rgb(color))
                    .justify_center()
                    .rounded_sm()
                    .child(mono(
                        n.to_string(),
                        11.,
                        if self.enabled && n == self.beat {
                            BG
                        } else if self.enabled && n == 1 {
                            GOLD
                        } else {
                            DIM
                        },
                    )),
            );
        }
        bar
    }
}

pub(super) fn play_label(playing: bool, compact: bool, r: &crate::rig::Rig) -> ButtonLabel {
    let (icon, title) = if playing {
        (Icon::Pause, r.text("Pause", "暂停"))
    } else {
        (Icon::Play, r.text("Play", "播放"))
    };
    if compact {
        ui::shortcut(title, "↵")
    } else {
        icon.shortcut(title, "↵")
    }
}

fn panel(short: bool) -> Div {
    ui::panel().min_w_0().p(px(if short { 14. } else { 18. }))
}

impl Studio {
    pub(crate) fn flash_tap(&mut self, cx: &mut Context<Self>) {
        self.practice.tap_flash = Some(cx.spawn(async move |this, cx| {
            gpui::Timer::after(std::time::Duration::from_millis(95)).await;
            let _ = this.update(cx, |s, cx| {
                s.practice.tap_flash = None;
                cx.notify();
            });
        }));
    }

    pub(crate) fn refresh_practice(&mut self, cx: &mut Context<Self>) {
        let open = self.rig.page == Page::Practice;
        let status = self.rig.session.monitor_status();
        let recording = status.is_some_and(|p| p.recording);
        let playing = self.rig.playing();
        let finished = self.practice.recording && !recording;
        let scan = open && (!self.practice.open || finished);
        if recording != self.practice.recording || playing != self.practice.playing {
            self.practice.recording = recording;
            self.practice.playing = playing;
            cx.notify();
        }
        self.practice.open = open;
        if finished {
            self.practice.files.takes = true;
        }
        let looping = self.rig.page == Page::Looper;
        self.refresh_loop(status, cx);
        if !open && !looping && self.rig.page != Page::Live {
            return;
        }
        if scan {
            self.scan_audio(cx);
        }
        let session = &self.rig.session;
        let mix = session.transport().mix();
        let beats = Beats {
            count: mix.beats,
            beat: status.map_or(0, |p| p.beat),
            enabled: mix.click > 0
                || (looping
                    && (session.transport().drums() > 0
                        || session.transport().loop_options().quantize)),
        };
        if *self.practice.beats.read(cx) != beats {
            self.practice.beats.update(cx, |b, cx| {
                *b = beats;
                cx.notify()
            });
        }
        if !open {
            return;
        }
        let next = Timeline::read(session);
        if !self.practice.timeline.read(cx).matches(&next) {
            self.practice.timeline.update(cx, |t, cx| {
                t.update(next);
                cx.notify()
            });
        }
    }

    pub(super) fn practice_page(&self, short: bool, narrow: bool, cx: &mut Context<Self>) -> Div {
        row()
            .flex_1()
            .min_h_0()
            .mx_5()
            .mb_4()
            .gap_3()
            .child(
                col()
                    .h_full()
                    .min_w_0()
                    .flex_1()
                    .gap_3()
                    .child(self.player(short, narrow, cx))
                    .child(self.metronome(short, cx)),
            )
            .child(self.audio_library(short, narrow, cx))
            .rounded_lg()
            .drag_over::<gpui::ExternalPaths>(|v, _, _, _| v.border_2().border_color(rgb(MINT)))
            .on_drop(cx.listener(|s, files: &gpui::ExternalPaths, _, cx| {
                s.drop_backing(files.paths(), cx);
            }))
    }

    fn passages(&self, narrow: bool, cx: &mut Context<Self>) -> Div {
        let r = &self.rig;
        let active = r.current_passage();
        let idle = !r.recording() && !r.session.transport().decoding();
        let mut bar = row().mt_2().gap_1p5().flex_shrink_0().child(label(
            r.text("Passages", "片段"),
            12.,
            DIM,
        ));
        for (i, slot) in r.passages().into_iter().enumerate() {
            let selected = slot.is_some() && slot == active;
            let title = if let Some(p) = slot {
                format!(
                    "{}   {} – {}   ·   {}%   {:+} st",
                    r.text("Recall", "载入"),
                    timeline::clock(p.region.0),
                    timeline::clock(p.region.1),
                    p.speed,
                    p.pitch
                )
            } else {
                r.text(
                    "Mark A and B, then save this passage",
                    "标记 A、B 后保存此片段",
                )
                .into()
            };
            let text = match slot {
                Some(p) if !narrow => format!("{}   {}%", i + 1, p.speed),
                Some(_) => (i + 1).to_string(),
                None => format!("＋ {}", i + 1),
            };
            bar = bar.child(
                action_button(
                    ("passage", i),
                    text,
                    if selected { MINT } else { FG },
                    Action::Hub(Command::Passage(i, false)),
                    idle && (slot.is_some() || (active.is_some() && r.studio_writable())),
                    cx,
                )
                .h(px(25.))
                .px_2()
                .when(selected, |v| v.bg(rgb(0x183c34)))
                .tooltip(ui::tooltip(title)),
            );
            if slot.is_some() {
                bar = bar.child(
                    action_button(
                        ("forget-passage", i),
                        "×",
                        DIM,
                        Action::Hub(Command::Passage(i, true)),
                        idle && r.studio_writable(),
                        cx,
                    )
                    .h(px(25.))
                    .px_1()
                    .tooltip(ui::tooltip(r.text("Remove bookmark", "移除片段标记"))),
                );
            }
        }
        let on = r.hub.ladder.is_some();
        bar.child(div().flex_1()).child(
            action_button(
                "ladder",
                r.text("＋5% / 3 loops", "每 3 遍提速 5%"),
                if on { GOLD } else { DIM },
                Action::Hub(Command::Ladder),
                on || r.can_accelerate(),
                cx,
            )
            .h(px(25.))
            .px_2()
            .when(on, |v| v.bg(rgb(WARM)))
            .tooltip(ui::tooltip(r.text(
                "Loop at least 0.5 s below 100%. After three passes, add five points up to 100%.",
                "选中至少半秒的循环并降到原速以下。每三遍加五个百分点，到原速停止。",
            ))),
        )
    }

    fn practice_slider(&self, control: PracticeControl, cx: &mut Context<Self>) -> Div {
        use PracticeControl::*;
        let r = &self.rig;
        let t = r.session.transport();
        let v = control.value(t);
        let (id, title, value, default, color) = match control {
            Tempo => (
                "bpm",
                r.text("Tempo", "速度"),
                format!("{v} BPM"),
                100,
                GOLD,
            ),
            Beats => (
                "beats",
                r.text("Beats / bar", "每小节拍数"),
                v.to_string(),
                4,
                GOLD,
            ),
            Click => (
                "click",
                r.text("Click", "节拍音量"),
                format!("{v}%"),
                25,
                GOLD,
            ),
            Track => (
                "track",
                if t.path()
                    .is_some_and(|p| p.starts_with(r.practice_home().join("takes")))
                {
                    r.text("Playback", "回放音量")
                } else {
                    r.text("Backing", "伴奏音量")
                },
                format!("{v}%"),
                55,
                MINT,
            ),
            Speed => ("speed", r.text("Speed", "变速"), format!("{v}%"), 100, BLUE),
            Pitch => (
                "pitch",
                r.text("Pitch", "移调"),
                format!("{v:+} {}", r.text("st", "半音")),
                0,
                LILAC,
            ),
        };
        let mut slider = ui::slider(id)
            .label(title)
            .range(control.range())
            .step(control.step())
            .default_value(default)
            .value(v)
            .display(value)
            .accent(color)
            .disabled(matches!(control, Track) && t.reamp())
            .on_change(cx.listener(move |s, &n, _, cx| {
                s.apply(Action::PracticeCommand(Jam::Set(control, n)), cx)
            }));
        if matches!(control, Tempo) {
            slider = slider
                .on_edit(cx.listener(|s, _, w, cx| s.open_prompt(overlays::Form::Tempo, w, cx)));
        }
        col().min_w_0().flex_1().child(slider)
    }

    fn metronome(&self, short: bool, cx: &mut Context<Self>) -> Div {
        let r = &self.rig;
        let m = r.session.transport().mix();
        let on = m.click > 0;
        let tapping = self.practice.tap_flash.is_some();
        panel(short)
            .h(px(if short { 154. } else { 178. }))
            .flex_shrink_0()
            .justify_between()
            .child(
                row()
                    .gap_3()
                    .child(ui::shortcut_switch(
                        "click-toggle",
                        ui::heading(Icon::Clock, r.text("Metronome", "节拍器"), GOLD),
                        "K",
                        on,
                        GOLD,
                        cx.listener(|s, _, _, cx| s.apply(Action::PracticeCommand(Jam::Click), cx)),
                    ))
                    .child(div().flex_1())
                    .when(r.page == Page::Looper, |v| {
                        v.child(
                            row()
                                .gap_1()
                                .child(label(r.text("Tempo", "速度"), 12., DIM))
                                .child(ui::keycap("←→")),
                        )
                    })
                    .when(on && !r.session.is_monitoring(), |v| {
                        v.child(label(
                            r.text("Space to hear click", "按空格听节拍"),
                            12.,
                            DIM,
                        ))
                    })
                    .when(on && r.session.is_monitoring() && r.session.muted(), |v| {
                        v.child(label(r.text("M to unmute", "按 M 取消静音"), 12., RED))
                    })
                    .child(
                        // Time the press itself, independent of how long it is held.
                        row()
                            .id("tap")
                            .px_2()
                            .h(px(32.))
                            .gap_1p5()
                            .rounded_md()
                            .bg(rgb(if tapping { GOLD } else { TILE }))
                            .cursor_pointer()
                            .hover(move |v| v.bg(rgb(if tapping { GOLD } else { WARM })))
                            .child(strong(
                                r.text("Tap tempo", "打拍定速"),
                                13.,
                                if tapping { BG } else { GOLD },
                            ))
                            .on_mouse_down(
                                gpui::MouseButton::Left,
                                cx.listener(|s, _, _, cx| {
                                    s.apply(Action::PracticeCommand(Jam::Tap), cx)
                                }),
                            )
                            .tooltip(ui::shortcut_tooltip(
                                r.text(
                                    "Press on each beat. Averages up to 6 intervals.",
                                    "跟着节拍连续按，取最近最多 6 个间隔的平均值。",
                                ),
                                "H",
                            )),
                    ),
            )
            .child(self.practice.beats.clone())
            .child(
                row()
                    .gap_4()
                    .child(self.practice_slider(PracticeControl::Tempo, cx))
                    .child(self.practice_slider(PracticeControl::Beats, cx))
                    .child(self.practice_slider(PracticeControl::Click, cx)),
            )
    }

    fn player(&self, short: bool, narrow: bool, cx: &mut Context<Self>) -> Div {
        use Playback::*;
        let r = &self.rig;
        let t = r.session.transport();
        let loaded = t.audio().is_some();
        let live = r.session.is_monitoring();
        let playing = r.playing();
        let repeat = t.mix().repeat;
        let take = t
            .path()
            .filter(|p| p.starts_with(r.practice_home().join("takes")));
        let name = if t.reamp() {
            r.text("Dry through current rig", "干声通过当前效果链")
                .to_owned()
        } else if let Some(path) = take {
            if files::dry(path) {
                r.text("Dry recording  /  No effects", "原始干声  /  无效果")
            } else {
                r.text("Wet recording  /  As recorded", "录制湿声  /  录制时的音色")
            }
            .to_owned()
        } else {
            t.path().and_then(|p| p.file_name()).map_or_else(
                || r.text("Backing track", "伴奏").to_owned(),
                |s| s.to_string_lossy().into_owned(),
            )
        };
        let status = if t.decoding() {
            r.text("Decoding…", "正在解码…")
        } else if t.reamp() && !live {
            r.text("Monitor to reamp", "开启监听后可过效果链")
        } else if t.reamp() && playing {
            r.text("Replaces live input", "已替代现场输入")
        } else if t.reamp() {
            r.text("Replaces live input", "将替代现场输入")
        } else if r.session.muted() {
            r.text("Muted", "已静音")
        } else if playing && !live {
            r.text("Playback only", "仅回放")
        } else if playing {
            r.text("Playing", "播放中")
        } else {
            r.text("Ready", "就绪")
        };
        let play = |id: &'static str, text: ButtonLabel, cmd, color, cx: &mut Context<Self>| {
            action_button(
                id,
                text,
                color,
                Action::PracticeCommand(Jam::Play(cmd)),
                if matches!(cmd, Toggle) {
                    r.session.can_play()
                } else {
                    loaded
                },
                cx,
            )
            .px(px(2.))
            .gap(px(if narrow { 3. } else { 5. }))
            .flex_1()
            .min_w_0()
        };
        panel(short)
            .flex_1()
            .min_h_0()
            .justify_between()
            .child(
                row()
                    .gap_2()
                    .child(Icon::Wave.draw(MINT))
                    .child(
                        ui::name(name.clone(), 15., FG)
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .id("track-title")
                            .when(self.show_hints(), |v| v.tooltip(ui::tooltip(name))),
                    )
                    .child(div().flex_1())
                    .child(
                        label(status, 12., if t.reamp() || playing { MINT } else { DIM })
                            .flex_shrink_0(),
                    )
                    .child(
                        ui::button(
                            "open-audio",
                            Icon::Folder.shortcut(r.text("Open audio", "打开伴奏"), "L"),
                            BLUE,
                            !t.decoding(),
                            cx.listener(|s, _, _, cx| s.choose_track(cx)),
                        )
                        .px_2(),
                    ),
            )
            .child(
                col()
                    .flex_1()
                    .min_h_0()
                    .py_2()
                    .justify_center()
                    .when(loaded, |v| v.child(self.practice.timeline.clone()))
                    .when(!loaded, |v| {
                        v.child(
                            col()
                                .id("open-empty")
                                .h_full()
                                .bg(rgb(WELL))
                                .rounded_lg()
                                .justify_center()
                                .items_center()
                                .gap_1()
                                .child(ui::emblem(Icon::Folder, BLUE))
                                .child(strong(
                                    r.text(
                                        "Drop a backing track or click to open",
                                        "拖入伴奏，或点击打开文件",
                                    ),
                                    14.,
                                    SILVER,
                                ))
                                .child(mono("WAV   MP3   FLAC   OGG   M4A   AAC", 11., SOFT))
                                .when(!t.decoding(), |v| {
                                    v.cursor_pointer()
                                        .hover(|s| s.bg(rgb(RECESSED)))
                                        .on_click(cx.listener(|s, _, _, cx| s.choose_track(cx)))
                                }),
                        )
                    }),
            )
            .child(
                row()
                    .gap(px(if narrow { 4. } else { 6. }))
                    .child(
                        play("play", play_label(playing, narrow, r), Toggle, MINT, cx)
                            .min_w(px(if narrow { 66. } else { 88. }))
                            .when(r.session.can_play(), |v| v.bg(rgb(0x183c34))),
                    )
                    .child(play(
                        "rewind",
                        ui::shortcut("−5 s", "←"),
                        SeekBy(-5.),
                        FG,
                        cx,
                    ))
                    .child(play(
                        "forward",
                        ui::shortcut("+5 s", "→"),
                        SeekBy(5.),
                        FG,
                        cx,
                    ))
                    .child(
                        div()
                            .w(px(1.))
                            .h(px(20.))
                            .mx_1()
                            .bg(rgb(EDGE))
                            .flex_shrink_0(),
                    )
                    .child(play(
                        "point-a",
                        ui::shortcut(r.text("Start", "起点"), "A"),
                        MarkStart,
                        BLUE,
                        cx,
                    ))
                    .child(play(
                        "point-b",
                        ui::shortcut(r.text("End", "终点"), "B"),
                        MarkEnd,
                        LILAC,
                        cx,
                    ))
                    .child(
                        action_button(
                            "repeat",
                            if narrow {
                                ui::shortcut(r.text("Loop", "循环"), "O")
                            } else {
                                Icon::Repeat.shortcut(r.text("Loop", "循环"), "O")
                            },
                            if repeat { GOLD } else { FG },
                            Action::PracticeCommand(Jam::Repeat),
                            loaded,
                            cx,
                        )
                        .px_1()
                        .flex_1()
                        .gap(px(if narrow { 3. } else { 5. }))
                        .min_w(px(if narrow { 58. } else { 78. }))
                        .when(repeat, |v| v.bg(rgb(WARM))),
                    )
                    .child(play(
                        "clear",
                        ui::shortcut(r.text("Clear", "清除"), "C"),
                        ClearRegion,
                        DIM,
                        cx,
                    )),
            )
            .when(loaded && take.is_none() && !t.reamp(), |v| {
                v.child(self.passages(narrow, cx))
            })
            .child(
                row()
                    .gap_4()
                    .pt(px(if short { 6. } else { 10. }))
                    .mt(px(if short { 8. } else { 14. }))
                    .border_t_1()
                    .border_color(rgb(LINE))
                    .child(self.practice_slider(PracticeControl::Track, cx))
                    .child(self.practice_slider(PracticeControl::Speed, cx))
                    .child(self.practice_slider(PracticeControl::Pitch, cx)),
            )
    }
}
