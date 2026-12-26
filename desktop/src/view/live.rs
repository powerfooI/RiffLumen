//! A performance surface using the same pedal slots, scene bank and MIDI queue as the editor.
use super::*;
use crate::rig::{Cue, Jam};
use rifflumen::session::Song;

impl Studio {
    pub(super) fn live_view(&self, window: &Window, cx: &mut Context<Self>) -> Div {
        let r = &self.rig;
        let s = &r.session;
        let board = s.board();
        let live = s.is_monitoring();
        let idle = !r.loading();
        let full = window.is_fullscreen();
        let compact = window.viewport_size().height < px(760.);
        let title = row()
            .h(px(58.))
            .flex_shrink_0()
            .gap_3()
            .pl(px(if full { 24. } else { 92. }))
            .pr_5()
            .bg(rgb(SURFACE))
            .child(ui::heading(Icon::Wave, r.text("Stage", "演奏模式"), GOLD))
            .child(div().flex_1())
            .when(r.recording(), |v| {
                v.child(button(
                    "stage-rec",
                    Icon::Stop.before("REC"),
                    RED,
                    Action::PracticeCommand(Jam::Record),
                    cx,
                ))
            })
            .child(button(
                "stage-midi",
                Icon::Midi.before(if r.midi.connected().is_some() {
                    "MIDI ON"
                } else {
                    "MIDI"
                }),
                if r.midi.connected().is_some() {
                    MINT
                } else {
                    DIM
                },
                Action::Midi(crate::rig::MidiCommand::Panel),
                cx,
            ))
            .child(button(
                "stage-tune",
                Icon::Tune.shortcut(r.text("Tuner", "调音器"), "T"),
                if r.stage.live_tuner { GOLD } else { FG },
                Action::Tuner,
                cx,
            ))
            .child(button(
                "stage-monitor",
                if live {
                    Icon::Stop.before(r.text("Stop", "停止监听"))
                } else {
                    Icon::Play.before(r.text("Monitor", "开始监听"))
                },
                if live { MINT } else { GOLD },
                Action::Listen,
                cx,
            ))
            .child(ui::button(
                "stage-full",
                if full {
                    r.text("Window", "窗口")
                } else {
                    r.text("Full screen", "全屏")
                },
                FG,
                true,
                cx.listener(|_, _, w, _| w.toggle_fullscreen()),
            ))
            .child(button(
                "stage-back",
                ui::shortcut(r.text("Board", "效果链"), "F2"),
                DIM,
                Action::Stage(Cue::Live),
                cx,
            ));
        let base = col().size_full().child(title);
        if r.stage.live_tuner {
            return base.child(div().h(px(18.))).child(self.tuner_page(cx));
        }
        let songs = r.shelf.setlist();
        let n = songs.len();
        let next = if r.stage.unlisted {
            songs.first()
        } else {
            Song::Next
                .index(r.stage.song, n)
                .ok()
                .and_then(|i| songs.get(i))
        };
        let mix = s.transport().mix();
        let mut scenes = row().gap_3().w_full().flex_shrink_0();
        for (i, scene) in board.scenes.iter().enumerate() {
            let stored = scene.is_some();
            let active = board.scene_matches(i) && r.stage.scene == i;
            let color = if active {
                GOLD
            } else if scene.is_some() {
                FG
            } else {
                SOFT
            };
            let tag = board.scene_cc[i]
                .map(|cc| format!("CC {cc}"))
                .unwrap_or_else(|| format!("F{}", 10 + i));
            let name = if scene.is_some() {
                format!("{}  {}", r.text("Scene", "场景"), i + 1)
            } else {
                format!(
                    "{}  {}  ·  {}",
                    r.text("Scene", "场景"),
                    i + 1,
                    r.text("Empty", "空")
                )
            };
            scenes = scenes.child(
                row()
                    .id(("stage-scene", i))
                    .min_w_0()
                    .flex_1()
                    .h(px(if compact { 58. } else { 72. }))
                    .px_4()
                    .rounded_lg()
                    .gap_3()
                    .border_1()
                    .border_color(rgb(if active { GOLD } else { LINE }))
                    .bg(rgb(if active { WARM } else { SURFACE }))
                    .child(div().size(px(9.)).rounded_full().bg(rgb(if active {
                        GOLD
                    } else {
                        WIRE
                    })))
                    .child(strong(name, 18., color))
                    .child(div().flex_1())
                    .child(mono(tag, 13., color))
                    .when(idle, |v| {
                        v.cursor_pointer()
                            .hover(|v| v.border_color(rgb(SILVER)))
                            .on_click(cx.listener(move |st, _, _, cx| {
                                st.apply(
                                    Action::Stage(if stored {
                                        Cue::Recall(i)
                                    } else {
                                        Cue::Scenes
                                    }),
                                    cx,
                                )
                            }))
                    }),
            );
        }
        let header = row()
            .gap_5()
            .flex_shrink_0()
            .child(
                col()
                    .flex_1()
                    .min_w_0()
                    .gap_1()
                    .child(mono(
                        if n > 0 && !r.stage.unlisted {
                            format!(
                                "{}  {:02} / {n:02}",
                                r.text("SETLIST", "演出曲目"),
                                r.stage.song + 1
                            )
                        } else {
                            r.text("CURRENT TONE", "当前音色").to_owned()
                        },
                        13.,
                        MINT,
                    ))
                    .child(ui::name(
                        board.name.clone(),
                        if compact { 34. } else { 46. },
                        FG,
                    ))
                    .child(
                        row()
                            .gap_2()
                            .child(action_button(
                                "prev-song",
                                Icon::Left,
                                FG,
                                Action::Stage(Cue::StepSong(Song::Previous)),
                                idle && n > 0,
                                cx,
                            ))
                            .child(action_button(
                                "next-song",
                                Icon::Right,
                                FG,
                                Action::Stage(Cue::StepSong(Song::Next)),
                                idle && n > 0,
                                cx,
                            ))
                            .child(button(
                                "stage-list",
                                r.text("Setlist", "曲目单"),
                                BLUE,
                                Action::Stage(Cue::Setlist),
                                cx,
                            ))
                            .when_some(next, |v, p| {
                                v.child(
                                    ui::name(
                                        format!("{}   {}", r.text("Next", "下一首"), p.name),
                                        15.,
                                        SILVER,
                                    )
                                    .flex_1(),
                                )
                            }),
                    ),
            )
            .child(
                col()
                    .w(px(300.))
                    .gap_2()
                    .child(
                        row()
                            .gap_2()
                            .child(mono(mix.bpm.to_string(), 32., FG))
                            .child(label("BPM", 14., DIM))
                            .child(div().flex_1())
                            .child(button(
                                "stage-click",
                                Icon::Clock.shortcut(r.text("Click", "节拍"), "K"),
                                if mix.click > 0 { MINT } else { DIM },
                                Action::PracticeCommand(Jam::Click),
                                cx,
                            ))
                            .child(button(
                                "stage-tap",
                                ui::shortcut("TAP", "H"),
                                GOLD,
                                Action::PracticeCommand(Jam::Tap),
                                cx,
                            )),
                    )
                    .child(self.practice.beats.clone())
                    .child(
                        row()
                            .gap_2()
                            .child(button(
                                "stage-scenes",
                                r.text("Edit scenes", "编辑场景"),
                                BLUE,
                                Action::Stage(Cue::Scenes),
                                cx,
                            ))
                            .when(board.scenes.iter().all(Option::is_none), |v| {
                                v.child(button(
                                    "stage-seed",
                                    r.text("Create trio", "创建三场景"),
                                    GOLD,
                                    Action::Stage(Cue::Seed),
                                    cx,
                                ))
                            }),
                    ),
            );
        let mut pedals = col()
            .id("stage-pedals")
            .flex_1()
            .min_h_0()
            .gap_3()
            .overflow_y_scroll();
        let slots: Vec<_> = board
            .lanes
            .iter()
            .enumerate()
            .flat_map(|(lane, fx)| {
                fx.iter()
                    .enumerate()
                    .map(move |(index, p)| (Slot { lane, index }, p))
            })
            .collect();
        let cols = if window.viewport_size().width < px(1120.) {
            5
        } else {
            6
        };
        for chunk in slots.chunks(cols) {
            let mut line = row().gap_3().flex_shrink_0();
            for &(slot, p) in chunk {
                let active = p.enabled && !s.bypassed();
                let tint = if active { art::family(p.kind).1 } else { SOFT };
                let cc = p.midi[3].map(|cc| format!("CC {cc}")).unwrap_or_else(|| {
                    if p.enabled {
                        "ON".into()
                    } else {
                        "OFF".into()
                    }
                });
                line = line.child(
                    col()
                        .id(("live-fx", slot.lane * 64 + slot.index))
                        .flex_1()
                        .min_w_0()
                        .rounded_lg()
                        .p_3()
                        .border_1()
                        .border_color(rgb(if active { tint } else { LINE }))
                        .bg(rgb(if active { RAISED } else { SURFACE }))
                        .gap_2()
                        .child(
                            row()
                                .justify_between()
                                .child(mono(
                                    format!("{} {:02}", LANES[slot.lane], slot.index + 1),
                                    12.,
                                    tint,
                                ))
                                .child(mono(cc, 12., tint)),
                        )
                        .child(
                            row()
                                .justify_between()
                                .child(ui::pedal_icon(art::shape(p.kind), tint, active))
                                .child(div().rounded_full().size(px(12.)).bg(rgb(if active {
                                    tint
                                } else {
                                    WIRE
                                }))),
                        )
                        .child(ui::name(p.kind.name(), 16., if active { FG } else { DIM }))
                        .cursor_pointer()
                        .hover(|v| v.bg(rgb(TILE)))
                        .on_click(
                            cx.listener(move |st, _, _, cx| st.apply(Action::Toggle(slot), cx)),
                        ),
                );
            }
            for _ in chunk.len()..cols {
                line = line.child(div().flex_1());
            }
            pedals = pedals.child(line);
        }
        let bottom = row()
            .gap_3()
            .px_5()
            .h(px(76.))
            .flex_shrink_0()
            .bg(rgb(SURFACE))
            .child(mono(
                if live { "LIVE" } else { "STOPPED" },
                14.,
                if live { MINT } else { DIM },
            ))
            .child(div().flex_1().min_w_0().child(self.meters.clone()))
            .child(button(
                "stage-bypass",
                Icon::Bypass.shortcut(r.text("Bypass", "旁通"), "B"),
                if s.bypassed() { GOLD } else { DIM },
                Action::Bypass,
                cx,
            ))
            .child(button(
                "stage-mute",
                Icon::Muted.shortcut(r.text("Mute", "静音"), "M"),
                if s.muted() { RED } else { DIM },
                Action::Mute,
                cx,
            ))
            .child(button(
                "stage-down",
                Icon::Minus,
                DIM,
                Action::Master(-1),
                cx,
            ))
            .child(mono(format!("{:+} dB", s.master_db()), 15., FG))
            .child(button("stage-up", Icon::Plus, DIM, Action::Master(1), cx));
        base.child(
            col()
                .p_5()
                .gap_4()
                .flex_1()
                .min_h_0()
                .child(header)
                .child(scenes)
                .child(pedals),
        )
        .child(bottom)
    }
}
