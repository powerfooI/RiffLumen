use super::*;

impl Studio {
    pub(super) fn key_guide(&self, cx: &mut Context<Self>) -> Div {
        let r = &self.rig;
        let group =
            |icon, title: &'static str, items: &[(&'static str, &'static str, &'static str)]| {
                let mut list = col()
                    .gap(px(5.))
                    .min_w_0()
                    .flex_1()
                    .child(ui::heading(icon, title, GOLD))
                    .child(ui::divider().my_1());
                for (key, en, zh) in items {
                    list =
                        list.child(
                            row()
                                .gap_2()
                                .h(px(21.))
                                .child(row().w(px(78.)).flex_shrink_0().child(
                                    ui::keycap(*key).text_color(rgb(SILVER)).text_size(px(11.)),
                                ))
                                .child(label(r.text(en, zh), 12.5, FG)),
                        );
                }
                list
            };
        ui::dialog(
            ui::dialog_panel()
                .w(px(940.))
                .child(
                    row()
                        .justify_between()
                        .child(strong(r.text("Keyboard shortcuts", "键盘快捷键"), 20., FG))
                        .child(button(
                            "keys-close",
                            ui::shortcut(r.text("Close", "关闭"), "Esc"),
                            DIM,
                            Action::Help,
                            cx,
                        )),
                )
                .child(
                    row()
                        .items_start()
                        .gap_5()
                        .child(group(
                            Icon::Sliders,
                            r.text("Pedalboard", "效果器面板"),
                            &[
                                ("Space", "Start or stop monitoring", "开启或停止监听"),
                                ("M  /  B", "Mute / bypass on board", "静音 / 旁通（面板）"),
                                ("−  /  +", "Adjust master", "调节总音量"),
                                ("T", "Tuner", "调音器"),
                                ("W", "Parallel routing", "并联路由"),
                                ("⌘F", "Search library", "搜索资源库"),
                                ("↑ ↓  /  ↵", "Select / open result", "搜索  /  选择 / 打开"),
                                ("←  /  →", "Effect bank category", "效果器库  /  切换分类"),
                                (r.text("⇧ Drag", "⇧ 拖动"), "Fine-tune knob", "微调旋钮"),
                                ("↵  /  ⌫", "Toggle / remove pedal", "开关 / 移除效果器"),
                                ("⌘D", "Duplicate pedal", "复制效果器"),
                                ("⌘Z  ⇧⌘Z", "Undo / redo", "撤销 / 重做"),
                                ("⌘S  ⇧⌘S", "Save copy / save as", "保存副本 / 另存为"),
                                ("⌘P", "Plugin user slots", "插件用户槽位"),
                                ("F6", "Switch language", "切换语言"),
                            ],
                        ))
                        .child(group(
                            Icon::Wave,
                            r.text("Practice and levels", "练习与电平"),
                            &[
                                ("J", "Practice", "练习室"),
                                ("L", "Open a backing track", "打开伴奏"),
                                ("R", "Start or finish recording", "开始或结束录音"),
                                ("F4", "Studio settings", "工作室设置"),
                                ("F9", "Levels and performance", "电平诊断与音频性能"),
                                ("G", "Measure in diagnostics", "在诊断页测量电平"),
                                ("K", "Practice  /  Metronome", "练习室  /  节拍器"),
                                ("H", "Practice  /  Tap tempo", "练习室  /  点击定速"),
                                ("↵", "Practice  /  Play or pause", "练习室  /  播放 / 暂停"),
                                ("[  /  ]", "Practice  /  Jump ±5 s", "练习室  /  跳转 ±5 秒"),
                                (
                                    "A  /  B",
                                    "Practice  /  Mark start / end",
                                    "练习室  /  设置起点 / 终点",
                                ),
                                (
                                    "O  /  C",
                                    "Practice  /  Repeat / clear",
                                    "练习室  /  循环 / 清除",
                                ),
                                (
                                    "Y",
                                    "Practice  /  Reamp last take",
                                    "练习室  /  重放最近干声",
                                ),
                            ],
                        ))
                        .child(group(
                            Icon::Double,
                            r.text("Comparison and stage", "音色对比与演出"),
                            &[
                                ("A  /  F7", "Compare / switch sides", "音色对比 / 切换"),
                                ("N  /  F8", "Match loudness", "响度匹配"),
                                ("C", "A/B  /  End comparison", "音色对比  /  结束并保留所选"),
                                ("V", "Scenes", "场景切换"),
                                ("F10 – F12", "Recall a scene", "调用场景"),
                                (
                                    "D  /  P",
                                    "Scenes  /  Create trio / trails",
                                    "场景  /  创建三场景 / 尾音",
                                ),
                                ("1 – 3", "Scenes  /  Recall", "场景  /  调用"),
                                ("W", "Scenes  /  Store settings", "场景  /  存入设置"),
                                ("D", "Board  /  Setlist", "面板  /  演出曲目"),
                                ("W  /  ↵", "Setlist  /  Add / load", "曲目  /  添加 / 载入"),
                                (
                                    "↑ ↓ / ← →",
                                    "Setlist  /  Select / move",
                                    "曲目  /  选择 / 移动",
                                ),
                                (
                                    "PgUp / Dn",
                                    "Setlist  /  Previous / next",
                                    "曲目  /  上一首 / 下一首",
                                ),
                            ],
                        )),
                )
                .child(
                    row().justify_between().children(
                        [
                            ("U", r.text("Looper and drums", "循环录音与鼓机")),
                            ("F5", r.text("MIDI input", "MIDI 输入")),
                            ("Z", r.text("MIDI page / Learn", "MIDI 页 / 学习控制器")),
                            ("Esc", r.text("Close or cancel", "关闭或取消")),
                        ]
                        .map(|(key, title)| {
                            row()
                                .gap_2()
                                .child(ui::keycap(key))
                                .child(label(title, 12., DIM))
                        }),
                    ),
                ),
        )
    }
}
