//! CLI help, keyboard-specific prompts and terminal layout text.
use rifflumen::{i18n::Language, session::MASTER_LIMIT_DB, Diagnostic};
use std::fmt::Display;

pub(crate) fn cli_language(tag: &str) -> rifflumen::Result<Language> {
    Language::parse(tag).map_err(|e| format!("{e} Use --lang en or --lang zh.").into())
}

macro_rules! terminal_text {
    (
        labels { $($key:ident: $en:literal, $zh:literal;)+ }
        messages { $($msg:ident($($arg:ident: $ty:ty),+): $fmt_en:literal, $fmt_zh:literal;)+ }
    ) => {
        pub(crate) trait TerminalText {
            $(fn $key(self) -> &'static str;)+
            $(fn $msg(self, $($arg: $ty),+) -> String;)+
        }
        impl TerminalText for Language {
            $(fn $key(self) -> &'static str {
                match self { Self::English => $en, Self::Chinese => $zh }
            })+
            $(fn $msg(self, $($arg: $ty),+) -> String {
                match self {
                    Self::English => format!($fmt_en, $($arg=$arg),+),
                    Self::Chinese => format!($fmt_zh, $($arg=$arg),+),
                }
            })+
        }
    };
}

pub(crate) fn help(lang: Language) -> String {
    match lang {
        Language::English => format!(include_str!("i18n/help.en.txt"), limit = MASTER_LIMIT_DB),
        Language::Chinese => format!(include_str!("i18n/help.zh.txt"), limit = MASTER_LIMIT_DB),
    }
}

pub(crate) fn describe(lang: Language, error: &(dyn std::error::Error + 'static)) -> String {
    use Diagnostic::*;
    match error.downcast_ref::<Diagnostic>() {
        Some(EmptySlot(n)) => match lang {
            Language::English => format!("User {n} is empty. Press S, then Tab to select a slot."),
            Language::Chinese => format!("User {n} 为空，按 S 再用 Tab 选择槽位"),
        },
        Some(CalibrationMonitorRequired) => lang.monitor_calibrate().into(),
        Some(PlaybackMonitorRequired) => lang.monitor_first().into(),
        Some(TrackRequired) => lang.choose_track().into(),
        Some(TakeRequired) => lang.record_first().into(),
        Some(RecordingActive) => lang.finish_take().into(),
        Some(LoopNotStopped) => lang.loop_save().into(),
        Some(BindingRequired) => lang.cc_first().into(),
        Some(EmptyScene) => lang.scene_empty().into(),
        Some(MonitorRequired) => lang.monitor_record().into(),
        _ => lang.describe(error),
    }
}

terminal_text! {
    labels {
        help_stage:"Looper / routing / setlist","循环 / 路由 / 曲目";
        routing_title:"ROUTING    /    A + B","ROUTING    /    双链路由";
        list_title:"SETLIST    /    LIVE","SETLIST    /    演出曲目";
        list_empty:"Press W to add the current rig.","按 W 添加当前音色";
        list_keys:"↑↓ Select   Enter Recall   W Add   ← → Move   Del Remove   Esc Back","↑↓ 选择   Enter 调用   W 添加   ← → 移动   Del 删除   Esc 返回";
        list_hint:"PgUp / PgDn or MIDI CC 93 / 94 to recall the previous / next rig","PgUp / PgDn 或 MIDI CC 93 / 94 切换上一个 / 下一个音色";
        list_tip:"PgUp / PgDn   Previous / Next","PgUp / PgDn   上一个 / 下一个";
        list_short:"W Add   Enter Load   ← → Move   Del","W 添加   Enter 调用   ← → 移动   Del";
        route_keys:"↑↓ Select    ← → Adjust    { } ×10    Del Reset    S Save    Esc Back","↑↓ 选择    ← → 调节    { } 十倍    Del 重置    S 保存    Esc 返回";
        route_short:"↑↓ Select   ← → Adjust   Del Reset","↑↓ 选择   ← → 调节   Del 重置";
        route_hint:"Shared A slots → A + B → POST     Crossover sends lows to A and highs to B.","共用 A 链前段 → A + B → POST    开启分频后，低频走 A，高频走 B";
        route_tip:"Crossover   A lows  ·  B highs","分频后，低频走 A，高频走 B";
        route_empty:"Press X and add an effect to B.","按 X 给 B 链添加效果器后路由生效";
        loop_title:"LOOPER    /    RHYTHM","LOOPER    /    循环与节奏";
        loop_keys:"Enter Record / Dub   P Stop   Y Undo / Redo   W WAV   Del Clear   Esc Back","Enter 录制 / 叠录    P 停止    Y 撤销 / 重做    W 导出    Del 清空    Esc 返回";
        loop_hint:"Space Monitor   ← → Tempo   K Click   D Drums   MIDI 90 / 91 / 92","空格 监听    ← → 速度    K 节拍    D 鼓机    MIDI 90 / 91 / 92";
        loop_short:"Enter Rec  P Stop  Y Undo  W WAV","Enter 录制  P 停止  Y 撤销  W 导出";
        loop_tip:"← → BPM   K Click   Del Clear   Esc","← → 速度   K 节拍   Del 清空   Esc";
        loop_save:"Press P to stop the loop before export.","请先按 P 停止循环再导出";
        loop_offline:"Space  Start monitoring","空格  开始监听";
        loop_limit:"30 s max  ·  Stop the loop with P and export before leaving monitoring.","最长 30 秒  ·  关闭监听前请按 P 停止循环并导出";

        quit_button: " Q Quit ", " Q 退出 ";
        help_button: " ? Help ", " ? 帮助 ";
        modified: "  •  Edited", "  •  已调整";
        space: "Space", "空格";
        space_short: "Space", "空格启停";
        switching: "Switching devices. Use arrows to skip ahead.", "正在切换设备，连按方向键可以跳过中间设备";
        muted: "Muted. Press M to unmute.", "软件输出已静音，按 M 恢复";
        bypassed: "Bypassed. Press B to restore effects.", "全局旁通中，按 B 恢复效果链";
        ampero_out: "Ampero phones use USB 01–02. P cycles outputs.", "Ampero 耳机默认监听 USB 01–02，按 P 切换";
        start_hint: "Lower volume, then Space to monitor.", "调低声卡音量后，按空格开始监听";
        ampero_in: "Ampero dry   L → CH 07    R → CH 08", "Ampero 干声   L → CH 07    R → CH 08";
        knob_hint: "Tab Select knob    [ ] Adjust    Enter Toggle    +/- Master", "Tab 选择旋钮    [ ] 调节    Enter 开关    +/- 总音量";
        knob_hint_short: "Tab Select   [ ] Adjust   Enter Toggle   +/- Vol", "Tab 选择   [ ] 调节   Enter 开关   +/- 音量";
        help_title: "RIFFLUMEN    /    KEYBOARD SHORTCUTS", "RIFFLUMEN    /    操作指南";
        help_monitor: "Start / stop monitoring", "开始 / 停止监听";
        help_presets: "Presets / 4 user slots", "出厂音色 / 4 个用户槽位";
        help_pages: "Chain / library / save", "效果链 / 音色库 / 保存";
        help_practice: "Practice / tune / record", "练习 / 调音 / 录音";
        help_knobs: "Select / adjust / scroll", "选旋钮 / 调节，也可滚轮";
        help_toggle: "Toggle selected effect", "开关选中的模块";
        help_states: "Bypass / echo / mute", "旁通 / 回声 / 静音";
        help_devices: "Input / output devices", "输入 / 输出设备";
        help_channels: "Input / output channels", "输入 / 输出通道";
        help_tools: "Calibrate / view / quit", "校准 / 精简布局 / 退出";
        help_back: "Close help", "关闭帮助";
        resize: "Resize terminal to 40 × 13 or larger", "请放大终端至 40 × 13";
        language_button: "F6 EN", "F6 中";
        language_help: "F6  Language", "F6  切换语言";

        recover_choice: "R   Restore edits", "R   恢复编辑";
        discard_choice: "D   Discard recovery copy", "D   丢弃恢复副本";
        defer_choice: "Q   Quit and keep the copy", "Q   退出并保留副本";
        recovery_read_only: "Recovered · read only · S to save", "已恢复，会话只读，按 S 另存预设";
        recovery_failed: "Recovery copy failed. Save your preset with S.", "恢复副本写入失败，请按 S 保存预设";

        compare_title: "A/B   /   COMPARE", "A/B   /   音色对比";
        perf_title: "DSP   /   PERFORMANCE", "DSP   /   实时性能";
        match_on: "N  Match ON", "N  匹配开启";
        match_off: "N  Match OFF", "N  匹配关闭";
        compare_keys: "Tab Switch   1–0 or L Load   N Match   Y Reamp   O Loop   C Keep active   Esc Back", "Tab 切换   1–0 或 L 加载   N 匹配   Y 干声   O 循环   C 保留当前   Esc 返回";
        compare_short: "Tab A/B  L Load  N Match  C Keep", "Tab 切换  L 载入  N 匹配  C 留当前";
        compare_tip: "Choose a different preset for this side. F7 switches sides on other pages.", "为当前一侧选择另一个音色。其他页面按 F7 随时切换。";
        compare_tip_short: "F7 Switch from other pages", "F7 在其他页面切换音色";
        swap_label: "Tab  Switch", "Tab  切换";
        keep_label: "C  Keep active", "C  保留当前";
        keep_short: "C  Keep", "C 留当前";
        load_short: "L  Load", "L 载入";
        reamp_tip: "R to record a dry take or choose one in L → TAKES", "R 录制干声，或在 L → TAKES 中选择录音";
        reamp_button: "Y Reamp", "Y 重放干声";
        loop_button: "O Loop", "O 循环";
        play_button: "Enter Play", "Enter 播放";
        pause_button: "Enter Pause", "Enter 暂停";
        load_label: "L  Load preset", "L  载入音色";
        perf_keys: "Space Monitor   H or Esc Back", "空格 监听   H 或 Esc 返回";
        no_favorites: "Press * to add a favorite.", "按 * 加入收藏";
        shelf_detail: "* Star   F All / Favorites / Recent", "* 收藏   F 全部 / 收藏 / 最近";
        help_compare: "Compare / match / DSP", "对比 / 响度匹配 / 性能";
        help_history: "Undo / redo", "撤销 / 重做";
        scenes_title: "SCENES   /   LIVE SET", "SCENES   /   演奏场景";
        scenes_button: "V Scenes", "V 场景";
        scene_empty: "Empty · W to store", "空场景 · W 写入";
        scene_store: "W  Store", "W  写入";
        scene_clear: "Del  Clear", "Del  清空";
        scene_seed: "D  Create trio", "D  生成三场景";
        scene_on: "P  Trails ON", "P  尾音开";
        scene_off: "P  Trails OFF", "P  尾音关";
        scene_keys: "← → Select   1–3 Recall   W Store   Del Clear   S Save preset   Esc Back", "← → 选择    1–3 切换    W 写入    Del 清空    S 保存预设    Esc 返回";
        scene_short: "1–3 Recall  W Store  P Trails  Esc", "1–3 切换  W 写入  P 尾音  Esc 返回";
        scene_hint: "F10–F12 Recall   [ ] Set CC   Z Learn   U Unbind", "F10–F12 切换场景    [ ] 设 CC    Z 学习    U 解绑";
        cc_first: "Learn a parameter with Z first.", "请先用 Z 为参数学习 CC";
        cc_range: "Y Heel   ⇧Y Toe   U Unbind", "Y 踏板起点   ⇧Y 终点   U 解绑";
        scene_mini: "F10–12  [ ] CC  Z Learn  U Clear CC", "F10–12 切换  [ ] CC  Z 学习  U 解绑";
        scene_start: "D Create trio  W Store current tone", "D 生成三场景  W 写入当前音色";
        scene_new: "D creates Clean, Rhythm and Lead from this rig. W stores the current settings.", "D 从当前音色生成清音、节奏和主音场景，W 单独写入当前设置。";
        scene_help: "Scenes / recall", "场景 / 切换";

        chain_title: "SIGNAL CHAIN", "SIGNAL CHAIN   /   效果链";
        chain_short: "CHAIN", "效果链";
        save_button: "S Save", "S 保存";
        back_button: "Esc Back", "Esc 返回";
        bank_title: "EFFECT BANK", "FX  /  备选阵列";
        bank_hint: "Drag to A, B or POST, or click to insert after selection", "拖到 A、B 或 POST    ·    点击插入选中模块之后";
        bank_short: "Drag or click to add", "拖到上方或点击添加";
        drag_hint: "Drag to A, B or POST", "拖到 A、B 或 POST";
        drop_hint: "Drop on the left or right half to insert before or after. Esc cancels.", "卡片左半插到前面，右半插到后面    ·    拖到板外或 Esc 取消";
        chain_keys: "V Lane   ↑↓ Select   Tab Param   ←→ Adjust   Enter Toggle   , . Move   ⇧V Next lane", "V 换路   ↑↓ 选模块   Tab 参数   ←→ 调节   Enter 开关   , . 排序   ⇧V 移到下一路";
        chain_keys_mid: "V Lane  ↑↓ Pick  Tab Param  ←→ Edit  Enter On/off  , . Move", "V 换路  ↑↓ 选择  Tab 参数  ←→ 调节  Enter 开关  , . 排序  ⇧V 跨路";
        chain_keys_short: "V Lane  ↑↓ Pick  Tab Param  ←→ Edit", "V 换路  ↑↓ 选择  Tab 参数  ←→ 调节";
        edit_keys: "A Add  D Remove  I File  S Save  Z / ⇧Z MIDI learn  U Unbind  Esc Back", "A 添加   D 移除   I 模型   S 保存   Z / ⇧Z MIDI 学习   U 解绑   Esc 返回";
        edit_keys_mid: "A Add  D Remove  I File  Z / ⇧Z MIDI learn  Esc Back", "A 添加   D 移除   I 模型   Z / ⇧Z MIDI 学习   Esc 返回";
        edit_keys_short: "A Add  D Del  Enter Toggle  Esc Back", "A 添加  D 移除  Enter 开关  Esc 返回";
        remove: "D Remove", "D 移除";

        library_title: "LOCAL LIBRARY", "LIBRARY   /   本地音色库";
        add_title: "ADD EFFECT", "ADD EFFECT   /   添加模块";
        save_title: "SAVE PRESET", "SAVE AS   /   保存预设";
        gain_title: "GAIN CALIBRATION", "GAIN   /   电平校准";
        jam_title: "PRACTICE", "PRACTICE   /   练习室";
        add_keys: "↑↓ Select   Enter Add   Esc Back", "↑↓ 选择   Enter 添加   Esc 返回";
        search_keys: "↑↓ Select   Enter Load   Esc Clear", "↑↓ 选择   Enter 加载   Esc 清除搜索";
        library_keys: "←→ Category  ↑↓ Select  / Search  Enter Load  Esc Back", "←→ 分类   ↑↓ 选择   / 搜索   Enter 加载   Esc 返回";
        library_detail: "V Target lane  U Refresh  Dry takes play through the chain.", "V 目标路径   U 刷新   干声录音会送入当前效果链";
        gain_keys: "I Input gain   G Preset level   Esc Cancel", "I 输入增益   G 预设音量   Esc 取消";
        save_keys: "Enter Save   Tab Target   Delete Clear   Esc Back", "Enter 保存   Tab 目标   Delete 清空   Esc 返回";
        overwrite: "Press Enter again to overwrite.", "目标已存在，再按 Enter 覆盖";
        jam_keys: "K Click  H Tap  T Tuner  R Record  Y Reamp  L Files  ↑↓ Select  ←→ Adjust  Esc Back", "K 节拍   H 打拍   T 调音   R 录音   Y 重放干声   L 文件   ↑↓ 选择   ←→ 调节   Esc 返回";
        jam_detail: "Enter Play/pause   [ ] Seek   A B Region   O Loop   C Clear", "Enter 播放   [ ] 跳转   A B 区间   O 循环   C 清除";
        empty_dir: "Add files here, then press U to refresh.", "目录为空，放入文件后按 U 刷新";
        tuner_stopped: "Press Space to monitor and tune.", "等待单音  ·  请先开启监听";
        tuner_off: "T   Enable tuner", "T   开启调音器";
        select_track: "L  Choose a backing track or take", "L  选择伴奏或录音";
        mark_region: "Enter Play/pause   A B Set region", "Enter  播放 / 暂停     A B  标记区间";
        load_record: "L  Load track     R  Record guitar", "L  载入伴奏     R  录制吉他";
        track_hint: "L  Load track    ·    Y  Reamp last take", "L  选择伴奏    ·    Y  重放最近的干声";
        library_narrow: "←→ Tabs  ↑↓ Pick  / Find  Enter Load", "←→ 分类  ↑↓ 选择  / 搜索  Enter 载入";
        library_tip: "V Lane   U Refresh   Esc Back", "V 路径   U 刷新   Esc 返回";
        save_narrow: "Enter Save  Tab Target  Del Clear", "Enter 保存  Tab 目标  Del 清空";
        name_narrow: "Name the preset. Esc cancels.", "输入预设名，Esc 取消";
        gain_narrow: "I Input   G Level   Esc Cancel", "I 输入   G 音量   Esc 取消";
        jam_narrow: "K Click H Tap T Tune R Rec Y Reamp", "K 节拍 H 打拍 T 调音 R 录音 Y 干声";
        jam_tip: "Enter Play  A B Loop  ↑↓ Pick  ←→ Edit", "Enter 播放 A B 循环 ↑↓ 选择 ←→ 调节";

        monitor_calibrate: "Press Space to monitor before calibrating.", "按空格开启监听后再校准";
        monitor_record: "Press Space to monitor before recording.", "按空格开始监听后才能录音";
        midi_disabled: "Use --midi-list to find a port, then --midi PORT to enable it.", "用 --midi-list 查看设备，用 --midi 编号启用";
        midi_learn: "Turn a MIDI knob or press a footswitch. Any key cancels.", "请转动 MIDI 旋钮或踩下踏板，任意键取消";
        record_first: "Record a take, then press Y to reamp it.", "录音后按 Y 重放干声";
        finish_take: "Press R to finish recording first.", "先按 R 完成录音";
        monitor_first: "Press Space to start monitoring.", "请先按空格开始监听";
        choose_track: "Press L to choose a track or take.", "按 L 选择伴奏或录音";

        need_terminal: "Run in an interactive terminal or use --help, --list or --render.", "请在交互终端运行，或使用 --help / --list / --render";
        midi_port: "Use a port number from --midi-list.", "请使用 --midi-list 列出的端口编号";
        import_alone: "Use --import alone or with --home.", "--import 请单独使用，可搭配 --home";
        preset_source: "Choose one preset source. Only STRIKE accepts --nam or --ir overrides.", "请选择一种音色来源。仅 STRIKE 可叠加 --nam 或 --ir。";
        peak_warning: "Peak exceeds 0 dBFS. Lower playback volume or reduce --gain and render again.", "峰值超过 0 dBFS，播放前请降低音量，或用 --gain 降低导出增益。";
    }
    messages {
        history(undo: usize, redo:usize): "Ctrl+Z Undo {undo}    Ctrl+Y Redo {redo}", "Ctrl+Z 撤销 {undo}    Ctrl+Y 重做 {redo}";
        tiny_title(state: &str): "{state}  RIFFLUMEN   Q Quit", "{state}  RIFFLUMEN   Q 退出";
        cal_input(old: i16, new: String): "I  Input gain   {old:+} → {new}", "I  输入增益   {old:+} → {new}";
        cal_level(old: i16, new: String): "G  Preset level   {old:+} → {new}", "G  预设音量   {old:+} → {new}";
        saved_take(seconds: f32): "Saved dry and wet takes  ·  {seconds:.1} s  ·  L → TAKES", "已保存干声与效果声  ·  {seconds:.1} s  ·  L → TAKES";
        expression(heel:i16,toe:i16): "Expression  {heel} → {toe}   ·   Y Heel   ⇧Y Toe", "表情踏板  {heel} → {toe}   ·   Y 起点   ⇧Y 终点";
        bound_cc(number: u8): "Mapped CC {number} · S saves the preset", "已绑定 CC {number} · S 保存到预设";
        repeated_ir(count: usize, taps: usize): " · {count} × {taps} taps · X to adjust Dedup", " · 原文件重复 {count} × {taps} 点 · X 页可调 Dedup";
        missing_arg(option: impl Display): "{option} requires a value.", "{option} 需要参数";
        gain_range(limit: i32): "--gain requires an integer from -{limit} to +{limit}.", "--gain 需要 -{limit} 到 +{limit} 之间的整数";
        unknown_arg(option: impl Display): "Unknown option {option}. See --help.", "未知参数 {option}，请查看 --help";
    }
}
