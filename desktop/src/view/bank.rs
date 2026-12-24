//! Browse processors without obscuring the destination on the board.
use super::{chain::Drag, *};

const GROUPS: [(&str, &str, &str); 10] = [
    ("", "All", "全部"),
    ("DYN", "Dynamics", "动态"),
    ("DRV", "Drive", "过载"),
    ("AMP", "Amps", "音箱"),
    ("CAB", "Cabs", "箱体"),
    ("FLT", "EQ / Filter", "均衡与滤波"),
    ("MOD", "Mod", "调制"),
    ("DLY", "Delay", "延迟"),
    ("REV", "Reverb", "混响"),
    ("VOL", "Level", "音量"),
];

#[derive(Default)]
pub(crate) struct Bank {
    group: usize,
    page: usize,
}

impl Bank {
    pub(crate) fn for_kind(k: Kind) -> Self {
        let group = GROUPS
            .iter()
            .position(|g| g.0 == art::family(k).0)
            .unwrap_or_default();
        Self { group, page: 0 }
    }

    pub(crate) fn step(&mut self, forward: bool) {
        let n = GROUPS.len();
        self.group = (self.group + if forward { 1 } else { n - 1 }) % n;
        self.page = 0;
    }

    fn entries(&self) -> Vec<Kind> {
        Kind::ALL
            .iter()
            .copied()
            .filter(|k| self.group == 0 || art::family(*k).0 == GROUPS[self.group].0)
            .collect()
    }
}

impl Studio {
    pub(super) fn palette(&self, lane: usize, narrow: bool, cx: &mut Context<Self>) -> Div {
        let r = &self.rig;
        let at = Slot {
            lane,
            index: r.session.board().lanes[lane].len(),
        };
        let replace = if let Page::Replace(slot) = r.page {
            Some(slot)
        } else {
            None
        };
        let entries = self.bank.entries();
        let columns = if narrow { 4 } else { 5 };
        let count = entries.len();
        let pages = count.div_ceil(columns * 2);
        let page = self.bank.page.min(pages.saturating_sub(1));
        let mut tabs = row()
            .child(ui::keycap("←→"))
            .gap_1()
            .flex_shrink_0()
            .border_b_1()
            .border_color(rgb(LINE));
        for (i, (_, en, zh)) in GROUPS.into_iter().enumerate() {
            let active = self.bank.group == i;
            tabs = tabs.child(
                row()
                    .id(("fx-family", i))
                    .h(px(29.))
                    .flex_1()
                    .min_w_0()
                    .justify_center()
                    .cursor_pointer()
                    .border_b_2()
                    .border_color(gpui::transparent_black())
                    .when(active, |v| v.border_color(rgb(GOLD)))
                    .hover(|s| s.bg(rgb(TILE)))
                    .child(label(r.text(en, zh), 12., if active { GOLD } else { DIM }))
                    .on_click(cx.listener(move |s, _, _, cx| {
                        s.bank = Bank { group: i, page: 0 };
                        cx.notify();
                    })),
            );
        }
        let mut grid = col().flex_1().min_h_0().justify_center().gap(px(6.));
        for line in entries.chunks(columns).skip(page * 2).take(2) {
            let mut cells = row().gap_2().h(px(57.)).flex_shrink_0();
            for &kind in line {
                let (family, color) = art::family(kind);
                let action =
                    replace.map_or(Action::Insert(kind, at), |slot| Action::Replace(kind, slot));
                let active = replace
                    .and_then(|s| s.pedal(r.session.board()))
                    .is_some_and(|fx| fx.kind == kind);
                let cell = row()
                    .id(("bank", kind as usize))
                    .min_w_0()
                    .flex_1()
                    .h_full()
                    .px_1()
                    .gap_1()
                    .bg(rgb(if active { SELECTED } else { RECESSED }))
                    .border_1()
                    .border_color(rgb(if active { color } else { LINE }))
                    .rounded_md()
                    .child(ui::pedal_icon(art::shape(kind), color, true))
                    .child(
                        col()
                            .flex_1()
                            .min_w_0()
                            .gap_1()
                            .child(mono(family, 10., color))
                            .child(
                                ui::name(kind.name(), 12., FG)
                                    .font_weight(gpui::FontWeight::SEMIBOLD),
                            ),
                    )
                    .cursor_pointer()
                    .hover(move |s| s.bg(rgb(TILE)).border_color(rgb(color)))
                    .on_click(cx.listener(move |s, _, _, cx| s.apply(action, cx)))
                    .when(replace.is_none(), |tile| {
                        tile.on_drag(Drag::New(kind), |d, _, _, cx| cx.new(|_| *d))
                    })
                    .when(self.show_hints(), |tile| {
                        let params = kind
                            .parameters()
                            .iter()
                            .map(|p| p.name)
                            .collect::<Vec<_>>()
                            .join(" | ");
                        tile.tooltip(ui::tooltip(format!("{}    /    {params}", kind.name())))
                    });
                cells = cells.child(cell);
            }
            for _ in line.len()..columns {
                cells = cells.child(
                    div()
                        .flex_1()
                        .px_1()
                        .border_1()
                        .border_color(gpui::transparent_black()),
                );
            }
            grid = grid.child(cells);
        }
        let title = replace
            .and_then(|slot| slot.pedal(r.session.board()))
            .map_or_else(
                || r.text("Effect bank", "效果器库").to_owned(),
                |fx| format!("{} {}", r.text("Replace", "替换"), fx.kind.name()),
            );
        col()
            .size_full()
            .px_4()
            .pb_1()
            .child(
                row()
                    .h(px(40.))
                    .gap_2()
                    .flex_shrink_0()
                    .child(mono(LANES[lane], 12., GOLD))
                    .child(strong(title, 14., FG))
                    .child(mono(format!("{count:02} FX"), 11., SOFT))
                    .child(div().flex_1())
                    .child(label(
                        if replace.is_some() {
                            r.text("Click to replace", "点击替换当前效果器")
                        } else {
                            r.text("Click to add or drag to a slot", "点击添加或拖至指定位置")
                        },
                        12.,
                        DIM,
                    ))
                    .when(pages > 1, |v| {
                        v.child(
                            ui::button(
                                "prev-fx",
                                Icon::Left,
                                FG,
                                page > 0,
                                cx.listener(move |s, _, _, cx| {
                                    s.bank.page = page.saturating_sub(1);
                                    cx.notify();
                                }),
                            )
                            .size(px(25.)),
                        )
                        .child(mono(format!("{} / {pages}", page + 1), 11., DIM))
                        .child(
                            ui::button(
                                "next-fx",
                                Icon::Right,
                                FG,
                                page + 1 < pages,
                                cx.listener(move |s, _, _, cx| {
                                    s.bank.page = page + 1;
                                    cx.notify();
                                }),
                            )
                            .size(px(25.)),
                        )
                    })
                    .child(
                        self.close_button("close-bank", cx)
                            .h(px(26.))
                            .bg(gpui::transparent_black()),
                    ),
            )
            .child(tabs)
            .child(grid)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn every_effect_is_reachable_in_its_replacement_group() {
        let mut bank = Bank::default();
        assert_eq!(bank.entries(), Kind::ALL);
        let mut count = 0;
        for _ in 1..GROUPS.len() {
            bank.step(true);
            let group = bank.entries();
            assert!(!group.is_empty());
            count += group.len();
            for kind in group {
                assert_eq!(Bank::for_kind(kind).group, bank.group);
            }
        }
        assert_eq!(count, Kind::ALL.len());
        bank.step(true);
        assert_eq!(bank.group, 0);
        bank.step(false);
        assert_eq!(bank.group, GROUPS.len() - 1);
    }
}
