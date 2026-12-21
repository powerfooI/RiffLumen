use super::*;

impl Studio {
    pub(super) fn key_guide(&self, cx: &mut Context<Self>) -> Div {
        let r = &self.rig;
        let group = |title: &'static str, items: &[(&'static str, &'static str, &'static str)]| {
            let mut list = col()
                .gap_2()
                .min_w_0()
                .flex_1()
                .child(strong(title, 15., GOLD));
            for (key, en, zh) in items {
                list = list.child(
                    row()
                        .gap_2()
                        .h(px(24.))
                        .child(mono(*key, 12., BLUE).w(px(79.)))
                        .child(label(r.text(en, zh), 13., FG)),
                );
            }
            list
        };
        ui::dialog(
            ui::dialog_panel()
                .w(px(760.))
                .child(
                    row()
                        .justify_between()
                        .child(strong(r.text("Keyboard shortcuts", "键盘快捷键"), 20., FG))
                        .child(button("keys-close", "✕  Esc", DIM, Action::Help, cx)),
                )
                .child(
                    row()
                        .items_start()
                        .gap_5()
                        .child(group(
                            r.text("Pedalboard", "效果器面板"),
                            &[
                                ("Space", "Start or stop monitoring", "开启或停止监听"),
                                (
                                    "M  /  B",
                                    "Mute / bypass outside Practice",
                                    "静音 / 旁通（练习室外）",
                                ),
                                ("−  /  +", "Adjust master", "调节总音量"),
                                ("T", "Tuner", "调音器"),
                                ("W", "Parallel routing", "并联路由"),
                                ("⌘F", "Search the library", "搜索资源库"),
                                ("↵  /  ⌫", "Toggle / remove pedal", "开关 / 移除效果器"),
                                ("⌘D", "Duplicate pedal", "复制效果器"),
                                ("⌘Z  ⇧⌘Z", "Undo / redo", "撤销 / 重做"),
                                ("⌘S  ⇧⌘S", "Save copy / save as", "保存副本 / 另存为"),
                                ("⌘P", "Plugin user slots", "插件用户槽位"),
                                ("F6", "Switch language", "切换语言"),
                            ],
                        ))
                        .child(group(
                            r.text("Practice and levels", "练习与电平"),
                            &[
                                ("J", "Practice", "练习室"),
                                ("L", "Open a backing track", "打开伴奏"),
                                ("R", "Start or finish recording", "开始或结束录音"),
                                ("F9", "Diagnostics", "性能诊断"),
                                ("G", "Measure in diagnostics", "在诊断页测量电平"),
                                ("K", "Practice · Metronome", "练习室 · 节拍器"),
                                ("H", "Practice · Tap tempo", "练习室 · 拍速"),
                                ("↵", "Practice · Play or pause", "练习室 · 播放 / 暂停"),
                                ("[  /  ]", "Practice · Jump ±5 s", "练习室 · 跳转 ±5 秒"),
                                (
                                    "A  /  B",
                                    "Practice · Mark start / end",
                                    "练习室 · 设置起点 / 终点",
                                ),
                                (
                                    "O  /  C",
                                    "Practice · Repeat / clear",
                                    "练习室 · 循环 / 清除",
                                ),
                                ("Y", "Practice · Reamp last take", "练习室 · 重放最近干声"),
                            ],
                        )),
                )
                .child(label(
                    r.text(
                        "F1 or ? opens this guide. Esc closes a panel or cancels a dialog.",
                        "按 F1 或 ? 显示快捷键，按 Esc 返回面板或取消对话框。",
                    ),
                    12.,
                    DIM,
                )),
        )
    }
}
