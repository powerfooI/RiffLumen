//! Shared navigation, keyboard controls and presentation for performance pages.
mod compare;
mod matching;
mod scenes;
mod setlist;

use super::*;
use crate::rig::{Cue, Jam};
use overlays::Form;
use rifflumen::{
    preset::{Preset, SCENES},
    session::{Playback, Song, MAX_SONGS},
};

fn panel(active: bool, tint: u32) -> Div {
    ui::panel()
        .flex_1()
        .min_w_0()
        .min_h_0()
        .p_4()
        .bg(rgb(if active { RAISED } else { SURFACE }))
        .border_1()
        .border_color(rgb(if active { tint } else { LINE }))
}

fn lane_summary(board: &Preset, lane: usize, compact: bool) -> (String, String) {
    let names = board.lanes[lane]
        .iter()
        .filter(|p| p.enabled)
        .map(|p| {
            p.file
                .as_ref()
                .and_then(|path| path.file_stem())
                .and_then(|v| v.to_str())
                .unwrap_or(p.kind.name())
        })
        .collect::<Vec<_>>();
    if names.is_empty() {
        return ("—".into(), "—".into());
    }
    let count = if compact { 2 } else { 3 };
    let full = names.join("  ›  ");
    let visible = if names.len() > count {
        format!(
            "{}   +{}",
            names[..count].join("  ›  "),
            names.len() - count
        )
    } else {
        full.clone()
    };
    (visible, full)
}

/// Each block follows the real slot order, including bypassed effects.
/// The underlines flag a different effect or settings at the same position.
fn path_rows(board: &Preset, compact: bool, other: Option<&Preset>) -> Div {
    let mut paths = col()
        .gap(px(if compact { 4. } else { 9. }))
        .p(px(if compact { 7. } else { 12. }))
        .bg(rgb(WELL))
        .rounded_md();
    for (i, lane) in LANES.iter().enumerate() {
        let (visible, full) = lane_summary(board, i, compact);
        let slots = &board.lanes[i];
        // Keep matching slot positions aligned even for unequal chain lengths.
        let columns = other.map_or(slots.len(), |p| slots.len().max(p.lanes[i].len()));
        let mut strip = row()
            .min_w_0()
            .w_full()
            .gap(px(if columns > 16 { 1. } else { 3. }));
        for (index, fx) in slots.iter().enumerate() {
            let changed = other.is_some_and(|b| b.lanes[i].get(index) != Some(fx));
            let color = if fx.enabled {
                art::family(fx.kind).1
            } else {
                WIRE
            };
            strip = strip.child(
                col()
                    .gap_1()
                    .flex_1()
                    .min_w_0()
                    .max_w(px(48.))
                    .child(
                        div()
                            .h(px(if compact { 4. } else { 6. }))
                            .rounded(px(1.5))
                            .bg(rgb(color)),
                    )
                    .when(other.is_some(), |v| {
                        v.child(div().h(px(2.)).when(changed, |v| v.bg(rgb(FG))))
                    }),
            );
        }
        for _ in slots.len()..columns {
            strip = strip.child(div().flex_1().min_w_0().max_w(px(48.)));
        }
        paths = paths.child(
            row()
                .gap_2()
                .child(mono(*lane, 11., [MINT, BLUE, LILAC][i]).w(px(32.)))
                .child(
                    col()
                        .id(("path-summary", i))
                        .flex_1()
                        .min_w_0()
                        .gap(px(3.))
                        .tooltip(ui::tooltip(full))
                        .child(
                            label(visible, 12., if slots.is_empty() { SOFT } else { SILVER })
                                .w_full()
                                .truncate(),
                        )
                        .when(!slots.is_empty(), |v| v.child(strip)),
                )
                .child(mono(format!("{:02}", slots.len()), 11., SOFT)),
        );
    }
    paths
}

impl Studio {
    pub(super) fn stage_nav(&self, narrow: bool, cx: &mut Context<Self>) -> Div {
        let r = &self.rig;
        let pair = r.session.alternate().is_some();
        let side_b = r.session.side_b();
        let ab = if pair {
            if side_b {
                Icon::Dot.after("A / B")
            } else {
                Icon::Dot.before("A / B")
            }
        } else {
            "A / B".into()
        };
        let mut tools = ui::segments().flex_shrink_0();
        for (i, (page, cue, title, hint)) in [
            (
                Page::Compare,
                Cue::Compare,
                ab,
                r.text("Compare complete tones   A", "对比整套音色   A"),
            ),
            (
                Page::Scenes,
                Cue::Scenes,
                r.text("Scenes", "场景").into(),
                r.text("Three scenes   V", "三个场景   V"),
            ),
            (
                Page::Setlist,
                Cue::Setlist,
                r.text("Setlist", "曲目").into(),
                r.text("Manage the setlist   D", "演出曲目管理   D"),
            ),
        ]
        .into_iter()
        .enumerate()
        {
            let selected = page == r.page || (page == Page::Compare && r.page == Page::ToneMatch);
            let tint = if page == Page::Compare && pair && side_b {
                BLUE
            } else {
                GOLD
            };
            tools = tools.child(
                action_button(
                    ("stage", i),
                    title,
                    if selected || (i == 0 && pair) {
                        tint
                    } else {
                        DIM
                    },
                    Action::Stage(cue),
                    r.can_save(),
                    cx,
                )
                .px(px(if narrow { 7. } else { 11. }))
                .h(px(27.))
                .bg(rgb(if selected { EDGE } else { WELL }))
                .when(self.show_hints(), |v| v.tooltip(ui::tooltip(hint))),
            );
        }
        tools
    }

    pub(super) fn stage_page(&self, short: bool, cx: &mut Context<Self>) -> Div {
        let r = &self.rig;
        let title = match r.page {
            Page::Compare => r.text("Compare", "音色对比"),
            Page::ToneMatch => r.text("Tone Match", "音色匹配"),
            Page::Scenes => r.text("Scenes", "场景切换"),
            _ => r.text("Setlist", "演出曲目"),
        };
        let head = row()
            .gap_2()
            .child(ui::heading(
                match r.page {
                    Page::Compare => Icon::Swap,
                    Page::ToneMatch => Icon::Wave,
                    Page::Scenes => Icon::Double,
                    _ => Icon::Library,
                },
                title,
                GOLD,
            ))
            .child(div().flex_1());
        let (head, body, hint) = match r.page {
            Page::Compare => self.compare_page(head, short, cx),
            Page::ToneMatch => self.match_page(head, short, cx),
            Page::Scenes => self.scenes_page(head, short, cx),
            _ => self.setlist_page(head, short, cx),
        };
        col()
            .mx_5()
            .mb_4()
            .min_h_0()
            .flex_1()
            .gap(px(if short { 10. } else { 15. }))
            .child(head.child(button(
                "stage-back",
                if r.page == Page::ToneMatch {
                    r.text("Esc   Back", "Esc   返回")
                } else {
                    r.text("Esc   Close", "Esc   关闭")
                },
                DIM,
                Action::Back,
                cx,
            )))
            .child(body)
            .child(label(hint, 12., DIM).truncate())
    }

    pub(crate) fn follow_song(&self) {
        if self.rig.page == Page::Setlist && !self.rig.shelf.setlist().is_empty() {
            self.songs
                .scroll_to_item(self.rig.stage.song, gpui::ScrollStrategy::Center);
        }
    }

    fn store_scene(&mut self, i: usize, w: &mut Window, cx: &mut Context<Self>) {
        if self.rig.session.board().scenes[i].is_some() {
            self.open_prompt(Form::StoreScene(i), w, cx);
        } else {
            self.apply(Action::Stage(Cue::Store(i)), cx);
        }
    }

    pub(crate) fn stage_key(&mut self, key: &str, w: &mut Window, cx: &mut Context<Self>) -> bool {
        use Cue::*;
        let r = &self.rig;
        let i = r.stage.scene;
        let n = r.shelf.setlist().len();
        let song = r.stage.song;
        let b = r.session.side_b();
        let command = match (r.page, key) {
            (_, "f7") => Swap,
            (_, "n" | "f8") => Match,
            (_, "f10") => Recall(0),
            (_, "f11") => Recall(1),
            (_, "f12") => Recall(2),
            (Page::Compare, "tab") => Swap,
            (Page::Compare, "right") if !b => Swap,
            (Page::Compare, "left") if b => Swap,
            (Page::Compare, "c") => {
                self.open_prompt(Form::KeepSide, w, cx);
                return true;
            }
            (Page::Compare, "o" | "y" | "enter") => {
                self.apply(Action::PracticeCommand(Jam::key(key).unwrap()), cx);
                return true;
            }
            (Page::Scenes, "1" | "2" | "3") => Recall(usize::from(key.as_bytes()[0] - b'1')),
            (Page::Scenes, "left" | "up") => SelectScene((i + SCENES - 1) % SCENES),
            (Page::Scenes, "right" | "down" | "tab") => SelectScene((i + 1) % SCENES),
            (Page::Scenes, "d") => Seed,
            (Page::Scenes, "p") => Trails,
            (Page::Scenes, "enter") => Recall(i),
            (Page::Scenes, "w") => {
                self.store_scene(i, w, cx);
                return true;
            }
            (Page::Scenes, "delete" | "backspace") if r.session.board().scenes[i].is_some() => {
                self.open_prompt(Form::ClearScene(i), w, cx);
                return true;
            }
            (Page::Setlist, "w") => Append,
            (Page::Setlist, "up") if n > 0 => SelectSong((song + n - 1) % n),
            (Page::Setlist, "down") if n > 0 => SelectSong((song + 1) % n),
            (Page::Setlist, "left") if song > 0 => MoveSong(song - 1),
            (Page::Setlist, "right") if song + 1 < n => MoveSong(song + 1),
            (Page::Setlist, "enter") if n > 0 => LoadSong(song),
            (Page::Setlist, "pageup") => StepSong(Song::Previous),
            (Page::Setlist, "pagedown") => StepSong(Song::Next),
            (Page::Setlist, "delete" | "backspace") if n > 0 => {
                self.open_prompt(Form::RemoveSong(song), w, cx);
                return true;
            }
            (_, "a") => Compare,
            (_, "v") => Scenes,
            (_, "d") => Setlist,
            _ => return false,
        };
        self.apply(Action::Stage(command), cx);
        true
    }
}
