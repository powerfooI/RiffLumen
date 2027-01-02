use super::*;

impl Studio {
    pub(super) fn key_guide(&self, cx: &mut Context<Self>) -> Div {
        let r = &self.rig;
        // Keep related shortcuts together. Each key gets the same cap as
        // its control, including the vector arrows and Return symbol.
        type Binding = (&'static str, &'static str, &'static str);
        let group = |icon, title: &'static str, items: &[&[Binding]]| {
            let mut list = col()
                .gap(px(3.))
                .child(ui::heading(icon, title, GOLD))
                .child(ui::divider().my_1());
            for line in items {
                let mut actions = row().gap_3().h(px(20.));
                for &(keys, en, zh) in *line {
                    let caps = row()
                        .gap_1()
                        .flex_shrink_0()
                        .when(line.len() <= 2, |v| v.min_w(px(40.)))
                        .children(
                            keys.split_whitespace()
                                .map(|key| ui::keycap(key).text_color(rgb(SILVER))),
                        );
                    actions = actions.child(
                        row()
                            .gap_1p5()
                            .when(line.len() == 2, |v| v.min_w(px(126.)))
                            .child(caps)
                            .child(label(r.text(en, zh), 12.5, FG)),
                    );
                }
                list = list.child(actions);
            }
            list
        };
        let column = || col().gap_3().flex_1().min_w_0();
        let board = column()
            .child(group(
                Icon::Sliders,
                r.text("Studio", "工作室"),
                &[
                    &[(
                        r.text("Space", "空格"),
                        "Start or stop monitoring",
                        "开启或停止监听",
                    )],
                    &[("M", "Mute", "静音"), ("B", "Board bypass", "面板旁通")],
                    &[("− +", "Adjust master", "调节总音量")],
                    &[("T", "Tuner", "调音器")],
                    &[
                        ("F4", "Settings", "设置"),
                        ("F9", "Diagnostics", "电平诊断"),
                    ],
                    &[("G", "Measure in diagnostics", "在诊断页测量电平")],
                    &[
                        ("F5", "MIDI", "MIDI"),
                        ("Z", "Learn in MIDI", "在 MIDI 页学习"),
                    ],
                    &[("F6", "Switch language", "切换语言")],
                    &[("F1 ?", "Keyboard shortcuts", "快捷键帮助")],
                    &[("Esc", "Go back or cancel", "返回上一级或取消")],
                    &[
                        ("⌘W", "Close window", "关闭窗口"),
                        ("⌘Q", "Quit", "退出应用"),
                    ],
                ],
            ))
            .child(group(
                Icon::Power,
                r.text("Pedalboard", "效果器面板"),
                &[
                    &[("W", "Parallel routing", "并联路由")],
                    &[("←→", "Effect bank category", "切换效果器库分类")],
                    &[
                        ("↵", "Toggle pedal", "开关效果器"),
                        ("⌫", "Remove pedal", "移除效果器"),
                    ],
                    &[("⌘D", "Duplicate pedal", "复制效果器")],
                    &[("⇧", "Hold and drag to fine-tune", "按住并拖动以微调旋钮")],
                    &[("⌘Z", "Undo", "撤销"), ("⇧⌘Z", "Redo", "重做")],
                    &[
                        ("⌘S", "Save copy", "保存副本"),
                        ("⇧⌘S", "Save as", "另存为"),
                    ],
                    &[("⌘P", "Plugin user slots", "插件用户槽位")],
                ],
            ));
        let practice = column()
            .child(group(
                Icon::Wave,
                r.text("Practice", "练习室"),
                &[
                    &[("J", "Open or close practice", "打开或关闭练习室")],
                    &[("L", "Open backing track", "打开伴奏")],
                    &[("R", "Start or finish recording", "开始或结束录音")],
                    &[("↵", "Play or pause", "播放或暂停")],
                    &[("←→ [ ]", "Jump back or ahead 5 s", "快退或快进 5 秒")],
                    &[
                        ("A", "Mark start", "设置起点"),
                        ("B", "Mark end", "设置终点"),
                    ],
                    &[("O", "Toggle loop", "开启或关闭循环")],
                    &[("C", "Clear loop points", "清除循环起止点")],
                    &[("Y", "Reamp last take", "最近干声过效果链")],
                    &[("K", "Toggle metronome", "开启或关闭节拍器")],
                    &[("H", "Tap tempo", "打拍定速")],
                ],
            ))
            .child(group(
                Icon::Repeat,
                r.text("Looper", "循环录音"),
                &[
                    &[("U", "Open or close looper", "打开或关闭循环录音")],
                    &[("↵", "Record, play or overdub", "录制、播放或叠录")],
                    &[("P", "Stop", "停止"), ("Y", "Undo or redo", "撤销或重做")],
                    &[
                        ("F", "Dry or wet", "干湿切换"),
                        ("I", "Bar sync", "小节同步"),
                    ],
                    &[
                        ("Z", "Reverse", "反向播放"),
                        ("O", "Half speed", "半速播放"),
                    ],
                    &[("D", "Next drum pattern", "切换鼓机节奏")],
                    &[("←→", "Adjust tempo", "调节速度")],
                    &[
                        ("W", "Export WAV", "导出 WAV"),
                        ("⌫", "Clear loop", "清空循环"),
                    ],
                ],
            ));
        let stage = column()
            .child(group(
                Icon::Double,
                r.text("Comparison and stage", "音色对比与演出"),
                &[
                    &[
                        ("A", "Compare", "音色对比"),
                        ("F7", "Switch sides", "切换音色"),
                    ],
                    &[("N F8", "Match loudness", "响度匹配")],
                    &[("←→ Tab", "A/B selection", "切换 A/B 音色")],
                    &[
                        ("↵", "Play A/B", "对比播放"),
                        ("O", "Loop", "循环"),
                        ("Y", "Reamp", "重放干声"),
                    ],
                    &[("C", "End comparison", "结束对比并保留所选")],
                    &[("V", "Scenes", "场景切换")],
                    &[("F10–F12", "Recall a scene", "调用场景")],
                    &[
                        ("1–3", "By number", "按编号调用"),
                        ("↵", "Recall selected", "调用选中场景"),
                    ],
                    &[("←→ ↑↓", "Select a scene", "选择场景")],
                    &[
                        ("D", "Create trio", "创建三场景"),
                        ("P", "Trails", "效果尾音"),
                    ],
                    &[
                        ("W", "Store scene", "存入场景"),
                        ("⌫", "Clear scene", "清空场景"),
                    ],
                ],
            ))
            .child(group(
                Icon::Library,
                r.text("Setlist and library", "曲目与资源库"),
                &[
                    &[("D", "Setlist from board", "从面板进入演出曲目")],
                    &[
                        ("W", "Add song", "添加曲目"),
                        ("↵", "Load song", "载入曲目"),
                    ],
                    &[
                        ("↑↓", "Select song", "选择曲目"),
                        ("←→", "Move song", "移动曲目"),
                    ],
                    &[
                        ("PgUp", "Previous song", "上一首"),
                        ("PgDn", "Next song", "下一首"),
                    ],
                    &[("⌫", "Remove song", "移除曲目")],
                    &[("⌘F", "Search library", "搜索资源库")],
                    &[
                        ("↑↓", "Select result", "选择结果"),
                        ("↵", "Open result", "打开结果"),
                    ],
                    &[("←→", "Audition adjacent model", "试听上一个或下一个模型")],
                ],
            ));
        ui::dialog(
            ui::dialog_panel()
                .w(px(940.))
                .max_h(px(640.))
                .p_5()
                .child(
                    row()
                        .gap_3()
                        .child(strong(r.text("Keyboard shortcuts", "键盘快捷键"), 20., FG))
                        .child(div().flex_1())
                        .children(
                            [
                                ("↵", r.text("Return", "回车")),
                                ("⌫", r.text("Delete", "删除")),
                                ("⇧", "Shift"),
                                ("⌘", "Command"),
                            ]
                            .map(|(symbol, name)| {
                                row()
                                    .gap_1()
                                    .child(ui::keycap(symbol))
                                    .child(label(name, 12., DIM))
                            }),
                        )
                        .child(div().w(px(1.)).h(px(16.)).bg(rgb(EDGE)))
                        .child(self.toolbar_button(
                            "keys-close",
                            Icon::Close,
                            Action::Help,
                            r.text("Close", "关闭"),
                            Some("Esc"),
                            cx,
                        )),
                )
                .child(
                    row()
                        .items_start()
                        .gap_5()
                        .child(board)
                        .child(practice)
                        .child(stage),
                ),
        )
    }
}
