use super::{overlays::Form, *};
use crate::rig::InstrumentEdit;
use rifflumen::{
    dsp::locks::{Lock, Locks},
    session::MAX_INSTRUMENTS,
};

impl Studio {
    fn lock_summary(&self, locks: Locks, trim: i16) -> Div {
        let r = &self.rig;
        let mut summary = row().gap_3().min_w_0().overflow_hidden().child(mono(
            format!("IN {trim:+} dB"),
            12.,
            MINT,
        ));
        for (key, name, unit, color) in [
            (Lock::Gate, r.text("Gate", "门限"), "dB", BLUE),
            (Lock::Transpose, r.text("Shift", "移调"), "st", GOLD),
            (Lock::Doubler, r.text("Width", "双轨"), "ms", LILAC),
        ] {
            if let Some([value, ..]) = locks.get(key) {
                summary = summary.child(mono(format!("{name} {value} {unit}"), 12., color));
            }
        }
        summary
    }

    pub(super) fn instrument_page(&self, short: bool, cx: &mut Context<Self>) -> Div {
        use InstrumentEdit::*;
        let r = &self.rig;
        let bank = &r.shelf.instruments;
        let active = bank.active(&r.session);
        let n = bank.entries().len();
        let locks = r.session.locks();
        let trim = locks
            .get(Lock::Input)
            .map_or(r.session.board().input_db, |v| v[0]);
        let capture = row()
            .gap_3()
            .p_4()
            .rounded_lg()
            .bg(rgb(SURFACE))
            .child(
                col()
                    .flex_1()
                    .min_w_0()
                    .gap_2()
                    .child(strong(
                        r.text("Current instrument", "当前乐器设置"),
                        16.,
                        FG,
                    ))
                    .child(self.lock_summary(locks, trim)),
            )
            .child(button(
                "measure-instrument",
                r.text("F9   Calibrate", "F9   校准"),
                BLUE,
                Action::Diagnostics,
                cx,
            ))
            .child(
                ui::button(
                    "add-instrument",
                    Icon::Plus.before(r.text("Save new", "保存新档案")),
                    GOLD,
                    n < MAX_INSTRUMENTS && !r.loading(),
                    cx.listener(|s, _, w, cx| s.open_prompt(Form::Instrument(Save), w, cx)),
                )
                .bg(rgb(WARM)),
            );
        let mut body=col().min_h_0().flex_1().gap_3()
            .child(label(r.text("Recall input trim and global locks without changing the preset, master or device.","一键调用输入增益与全局锁定项，保留当前预设、总音量和设备。"),13.,SOFT))
            .child(capture)
            .child(row().justify_between()
                .child(strong(r.text("Saved instruments","已保存的乐器"),15.,FG))
                .child(mono(format!("{n:02} / {MAX_INSTRUMENTS}"),12.,DIM)));
        if n == 0 {
            return body.child(col().flex_1().items_center().justify_center().gap_3().rounded_xl().bg(rgb(SURFACE))
                .child(mono("01   /   02   /   03",14.,MINT))
                .child(strong(r.text("Set up your first instrument","添加第一把琴"),19.,FG))
                .child(label(r.text("Calibrate the input in F9, choose global locks, then save a name for this guitar or bass.","在 F9 页面校准输入，选择全局锁定项，再为这把吉他或贝斯命名保存。"),14.,DIM)));
        }
        let mut list = col()
            .id("instrument-list")
            .overflow_y_scroll()
            .min_h_0()
            .flex_1()
            .gap_2();
        for (i, entry) in bank.entries().iter().enumerate() {
            let current = active == Some(i);
            let mut item =
                row()
                    .flex_shrink_0()
                    .h(px(if short { 70. } else { 80. }))
                    .px_3()
                    .gap_2()
                    .rounded_lg()
                    .border_1()
                    .border_color(rgb(if current { MINT } else { EDGE }))
                    .bg(rgb(SURFACE))
                    .child(mono(
                        format!("{:02}", i + 1),
                        13.,
                        if current { MINT } else { DIM },
                    ))
                    .child(
                        col()
                            .min_w_0()
                            .flex_1()
                            .gap_1()
                            .child(strong(entry.name.clone(), 16., FG).truncate())
                            .child(self.lock_summary(
                                entry.locks,
                                entry.locks.get(Lock::Input).unwrap()[0],
                            )),
                    )
                    .child(action_button(
                        ("load-instrument", i),
                        if current {
                            r.text("Active", "使用中")
                        } else {
                            r.text("Load", "调用")
                        },
                        MINT,
                        Action::LoadInstrument(i),
                        !current && !r.loading(),
                        cx,
                    ));
            for (j, (title, edit, color)) in [
                (r.text("Update", "更新"), Update(i), GOLD),
                (r.text("Rename", "重命名"), Rename(i), SOFT),
                (r.text("Delete", "删除"), Remove(i), RED),
            ]
            .into_iter()
            .enumerate()
            {
                item = item.child(ui::button(
                    ("instrument-edit", i * 3 + j),
                    title,
                    color,
                    !r.loading() && !(j == 0 && current),
                    cx.listener(move |s, _, w, cx| s.open_prompt(Form::Instrument(edit), w, cx)),
                ));
            }
            list = list.child(item);
        }
        body = body.child(list);
        body
    }
}
