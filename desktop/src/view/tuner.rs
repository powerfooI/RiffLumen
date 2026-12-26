//! Chromatic detection stays independent of the optional open-string target.
use super::*;
use rifflumen::practice::Note;
use rifflumen_ui::{Pitch, Tuning};

impl Studio {
    pub(crate) fn refresh_tuner(&mut self, cx: &mut Context<Self>) {
        let note = self.rig.session.tuner_note();
        let live = self.rig.session.is_monitoring();
        let lang = self.rig.language;
        self.tuner.update(cx, |t, cx| {
            if note.is_none() && t.note.is_none() && t.live == live && t.lang == lang {
                return;
            }
            t.note = note;
            t.live = live;
            t.lang = lang;
            cx.notify();
        });
    }

    pub(super) fn tuner_page(&self, cx: &mut Context<Self>) -> Div {
        let r = &self.rig;
        let muted = r.session.muted();
        ui::panel()
            .flex_1()
            .min_h_0()
            .mx_5()
            .mb_4()
            .child(
                row()
                    .flex_shrink_0()
                    .px_5()
                    .py_3()
                    .gap_4()
                    .child(ui::heading(Icon::Tune, r.text("Tuner", "调音器"), GOLD))
                    .child(self.reference_control(cx))
                    .child(div().flex_1())
                    .child(
                        ui::shortcut_switch(
                            "tuner-mute",
                            ui::heading(
                                if muted { Icon::Muted } else { Icon::Speaker },
                                r.text("Mute output", "输出静音"),
                                if muted { RED } else { DIM },
                            ),
                            "M",
                            muted,
                            RED,
                            cx.listener(|s, _, _, cx| s.apply(Action::Mute, cx)),
                        )
                        .px_2()
                        .tooltip(ui::tooltip(r.text(
                            "Closing the tuner restores the previous mute setting",
                            "退出调音器后恢复原来的静音状态",
                        ))),
                    )
                    .child(self.toolbar_button(
                        "close-tuner",
                        Icon::Close,
                        Action::Tuner,
                        r.text("Close tuner", "关闭调音器"),
                        Some("T"),
                        cx,
                    )),
            )
            .child(ui::divider())
            .child(self.tuner.clone())
    }

    fn reference_control(&self, cx: &mut Context<Self>) -> Div {
        let hz = self.tuner.read(cx).reference;
        let control = |id: &'static str, caption: ButtonLabel, next, cx: &mut Context<Self>| {
            ui::button(
                id,
                caption,
                FG,
                (430..=450).contains(&next),
                cx.listener(move |s, _, _, cx| {
                    s.tuner.update(cx, |t, cx| {
                        t.reference = next;
                        cx.notify();
                    });
                    cx.notify();
                }),
            )
            .h(px(26.))
            .bg(rgb(WELL))
        };
        ui::segments()
            .child(control("lower-reference", Icon::Minus.into(), hz - 1, cx))
            .child(
                control("reset-reference", format!("A4 = {hz} Hz").into(), 440, cx).tooltip(
                    ui::tooltip(self.rig.text("Reset to 440 Hz", "恢复到 440 Hz")),
                ),
            )
            .child(control("raise-reference", Icon::Plus.into(), hz + 1, cx))
    }

    pub(crate) fn tuner_key(&self, key: &str, cx: &mut Context<Self>) -> bool {
        let Ok(number @ 0..=6) = key.parse::<usize>() else {
            return false;
        };
        self.tuner.update(cx, |t, cx| {
            t.select(number);
            cx.notify();
        });
        true
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Preset {
    Standard,
    DropD,
    Dadgad,
    Bass,
}

impl Preset {
    // MIDI keys from the lowest string to the highest. String 1 is on the right.
    fn strings(self) -> &'static [i16] {
        match self {
            Self::Standard => &[40, 45, 50, 55, 59, 64],
            Self::DropD => &[38, 45, 50, 55, 59, 64],
            Self::Dadgad => &[38, 45, 50, 55, 57, 62],
            Self::Bass => &[28, 33, 38, 43],
        }
    }
}

pub(crate) struct Tuner {
    note: Option<Note>,
    live: bool,
    lang: Language,
    reference: i16,
    preset: Preset,
    locked: Option<i16>,
}

impl Default for Tuner {
    fn default() -> Self {
        Self {
            note: None,
            live: false,
            lang: Language::default(),
            reference: 440,
            preset: Preset::Standard,
            locked: None,
        }
    }
}

impl Tuner {
    fn text(&self, en: &'static str, zh: &'static str) -> &'static str {
        if self.lang == Language::Chinese {
            zh
        } else {
            en
        }
    }

    fn select(&mut self, number: usize) {
        let strings = self.preset.strings();
        if number == 0 {
            self.locked = None;
        } else if number <= strings.len() {
            let key = strings[strings.len() - number];
            self.locked = (self.locked != Some(key)).then_some(key);
        }
    }

    fn target(&self, midi: i16) -> Note {
        let hz = f32::from(self.reference) * 2f32.powf(f32::from(midi - 69) / 12.);
        Note {
            midi,
            hz,
            cents: 0.,
        }
    }

    // The detector provides absolute Hz. Recalculate both the nearest note and
    // the offset when the reference changes, even during a sustained note.
    fn reading(&self) -> (Option<Note>, Option<Pitch>) {
        let Some(input) = self.note.filter(|n| n.hz.is_finite() && n.hz > 0.) else {
            return (self.locked.map(|m| self.target(m)), None);
        };
        let key = 69. + 12. * (input.hz / f32::from(self.reference)).log2();
        let nearest = key.round() as i16;
        let target = self.target(self.locked.unwrap_or(nearest));
        let pitch = Pitch {
            name: self.target(nearest).name().into(),
            hz: input.hz,
            cents: (key - f32::from(target.midi)) * 100.,
        };
        (Some(target), Some(pitch))
    }

    fn status(&self, pitch: Option<&Pitch>) -> &'static str {
        match pitch {
            _ if !self.live => self.text(
                "Press Space to monitor, then pluck one string",
                "按空格开启监听，然后拨一根弦",
            ),
            None => self.lang.tune_note(),
            Some(p) if p.cents.abs() > 250. => {
                self.text("Check the string and octave", "请核对琴弦和八度")
            }
            Some(p) => match p.tuning() {
                Tuning::Center => self.text("In tune", "音准居中"),
                Tuning::Flat => self.text("Flat, tune up", "偏低，调高"),
                Tuning::Sharp => self.text("Sharp, tune down", "偏高，调低"),
            },
        }
    }

    fn string_guide(
        &self,
        active: Option<i16>,
        tint: u32,
        short: bool,
        cx: &mut Context<Self>,
    ) -> Div {
        let mut presets = ui::segments();
        for (i, (preset, title)) in [
            (Preset::Standard, self.text("Standard", "标准吉他")),
            (Preset::DropD, "Drop D"),
            (Preset::Dadgad, "DADGAD"),
            (Preset::Bass, self.text("Bass", "四弦贝斯")),
        ]
        .into_iter()
        .enumerate()
        {
            let selected = self.preset == preset;
            presets = presets.child(
                ui::button(
                    ("tuning", i),
                    title,
                    if selected { GOLD } else { DIM },
                    true,
                    cx.listener(move |t, _, _, cx| {
                        t.preset = preset;
                        t.locked = None;
                        cx.notify();
                    }),
                )
                .h(px(27.))
                .bg(rgb(if selected { WARM } else { WELL })),
            );
        }
        let keys = self.preset.strings();
        let mut strings = row().gap_2();
        for (i, &key) in keys.iter().enumerate() {
            let number = keys.len() - i;
            let target = self.target(key);
            let selected = active == Some(key);
            let color = if selected { tint } else { FG };
            strings = strings.child(
                row()
                    .id(("string", number))
                    .flex_1()
                    .justify_center()
                    .gap_3()
                    .h(px(if short { 52. } else { 64. }))
                    .rounded_lg()
                    .border_1()
                    .border_color(rgb(if selected { color } else { EDGE }))
                    .bg(rgb(if !selected {
                        TILE
                    } else if color == MINT {
                        MINT_BG
                    } else {
                        WARM
                    }))
                    .cursor_pointer()
                    .hover(|s| s.border_color(rgb(FG)))
                    .child(ui::keycap(number.to_string()))
                    .child(
                        col()
                            .items_center()
                            .child(strong(target.name(), 19., color))
                            .child(mono(format!("{:.1} Hz", target.hz), 11., DIM)),
                    )
                    .on_click(cx.listener(move |t, _, _, cx| {
                        t.select(number);
                        cx.notify();
                    })),
            );
        }
        col()
            .flex_shrink_0()
            .px_5()
            .py_3()
            .gap_2()
            .child(
                row()
                    .gap_3()
                    .child(presets)
                    .child(div().flex_1())
                    .child(if let Some(key) = self.locked {
                        let name = self.target(key).name();
                        label(
                            format!("{}  {name}", self.text("Locked to", "已锁定")),
                            13.,
                            GOLD,
                        )
                    } else {
                        label(
                            self.text("Select a string to lock", "点选琴弦锁定目标"),
                            12.,
                            DIM,
                        )
                    })
                    .child(
                        ui::button(
                            "auto-target",
                            self.text("Auto", "自动"),
                            if self.locked.is_none() { MINT } else { FG },
                            true,
                            cx.listener(|t, _, _, cx| {
                                t.locked = None;
                                cx.notify();
                            }),
                        )
                        .child(ui::keycap("0"))
                        .bg(rgb(if self.locked.is_none() {
                            MINT_BG
                        } else {
                            TILE
                        })),
                    ),
            )
            .child(strings)
    }
}

impl Render for Tuner {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let short = window.viewport_size().height < px(790.);
        let (target, pitch) = self.reading();
        let cents = pitch.as_ref().map(|p| p.cents);
        let tint = match pitch.as_ref().map(Pitch::tuning) {
            Some(Tuning::Center) => MINT,
            None if target.is_none() => SOFT,
            _ => GOLD,
        };
        let name = target.map_or_else(|| "—".into(), Note::name);
        let measured = pitch
            .as_ref()
            .map_or_else(|| "— Hz".into(), |p| format!("{}  {:.1} Hz", p.name, p.hz));
        let goal = target.map_or_else(|| "— Hz".into(), |n| format!("{:.1} Hz", n.hz));
        let frequency = |title, value: String| {
            col()
                .flex_1()
                .items_center()
                .gap_1()
                .child(label(title, 13., DIM))
                .child(mono(value, 17., SILVER))
        };
        let meter = col()
            .flex_1()
            .min_h_0()
            .items_center()
            .justify_center()
            .gap(px(if short { 10. } else { 20. }))
            .px_10()
            .child(
                row()
                    .w_full()
                    .max_w(px(850.))
                    .child(frequency(self.text("Input", "实测音高"), measured))
                    .child(
                        row().w(px(224.)).justify_center().child(
                            strong(name, if short { 72. } else { 96. }, tint)
                                .line_height(px(if short { 82. } else { 108. })),
                        ),
                    )
                    .child(frequency(self.text("Target", "目标频率"), goal)),
            )
            .child(
                col()
                    .w_full()
                    .max_w(px(1100.))
                    .gap_2()
                    .child(ui::tuning_scale(cents).h(px(if short { 68. } else { 94. })))
                    .child(
                        row()
                            .justify_between()
                            .child(mono("♭  −50", 14., DIM))
                            .child(mono(
                                cents.map_or("— cents".into(), |v| format!("{v:+.1} cents")),
                                22.,
                                tint,
                            ))
                            .child(mono("+50  ♯", 14., DIM)),
                    ),
            )
            .child(strong(self.status(pitch.as_ref()), 17., FG));
        col()
            .flex_1()
            .min_h_0()
            .child(meter)
            .child(ui::divider())
            .child(self.string_guide(target.map(|n| n.midi), tint, short, cx))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drop_d_lock_keeps_the_target_when_the_input_is_two_semitones_sharp() {
        let mut tuner = Tuner {
            preset: Preset::DropD,
            live: true,
            ..Default::default()
        };
        tuner.note = Some(tuner.target(40));
        tuner.select(6);
        let (target, input) = tuner.reading();
        assert_eq!(target.unwrap().name(), "D2");
        let input = input.unwrap();
        assert_eq!(input.name.as_ref(), "E2");
        assert!((input.cents - 200.).abs() < 0.01);
        tuner.select(0);
        let (target, input) = tuner.reading();
        assert_eq!(target.unwrap().name(), "E2");
        assert_eq!(input.unwrap().tuning(), Tuning::Center);
    }

    #[test]
    fn changing_reference_retargets_a_held_note_and_resets_to_concert_pitch() {
        let mut tuner = Tuner::default();
        tuner.note = Some(tuner.target(45));
        tuner.reference = 432;
        let (target, input) = tuner.reading();
        assert_eq!(target.unwrap().hz, 108.);
        assert!((input.unwrap().cents - 31.77).abs() < 0.01);
        tuner.reference = 440;
        assert_eq!(tuner.reading().1.unwrap().tuning(), Tuning::Center);
    }

    #[test]
    fn bass_strings_count_from_high_to_low_and_stay_selectable_in_silence() {
        let mut tuner = Tuner {
            preset: Preset::Bass,
            ..Default::default()
        };
        tuner.select(1);
        assert_eq!(tuner.reading().0.unwrap().name(), "G2");
        tuner.select(4);
        tuner.select(6);
        let (target, input) = tuner.reading();
        assert_eq!(target.unwrap().name(), "E1");
        assert!(input.is_none());
        tuner.select(4);
        assert!(tuner.reading().0.is_none());
    }
}
