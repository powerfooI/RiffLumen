//! Keep the two translations together. Both format strings are checked at
//! compile time, including their argument names and numeric formatting.
use super::Language;
use std::fmt::Display;

macro_rules! labels {
    ($($key:ident: $en:literal, $zh:literal;)+) => {
        impl Language {
            $(pub const fn $key(self) -> &'static str {
                match self {
                    Self::English => $en,
                    Self::Chinese => $zh,
                }
            })+
        }
    };
}

macro_rules! messages {
    ($($key:ident($($arg:ident: $ty:ty),+): $en:literal, $zh:literal;)+) => {
        impl Language {
            $(pub fn $key(self, $($arg: $ty),+) -> String {
                match self {
                    Self::English => format!($en, $($arg=$arg),+),
                    Self::Chinese => format!($zh, $($arg=$arg),+),
                }
            })+
        }
    };
}

labels! {
    help_stage:"Looper / routing / setlist","循环 / 路由 / 曲目";
    routing_title:"ROUTING    /    A + B","ROUTING    /    双链路由";
    list_title:"SETLIST    /    LIVE","SETLIST    /    演出曲目";
    list_full:"Setlist full (24 rigs or 1 MiB).","曲目已满，最多 24 项或 1 MiB";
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
    route_prefix:"Shared A slots","共用 A 前段";
    route_split:"Crossover","分频点";
    route_mix:"Blend","混合比例";
    route_full:"Full range","全频";
    route_level:"Trim","增益";
    route_pan:"Pan","声像";
    route_delay:"Delay","延时";
    route_phase:"Polarity","极性";
    route_normal:"Normal","正常";
    route_invert:"Inverted","反相";
    loop_title:"LOOPER    /    RHYTHM","LOOPER    /    循环与节奏";
    loop_keys:"Enter Record / Dub   P Stop   Y Undo / Redo   W WAV   Del Clear   Esc Back","Enter 录制 / 叠录    P 停止    Y 撤销 / 重做    W 导出    Del 清空    Esc 返回";
    loop_hint:"Space Monitor   ← → Tempo   K Click   D Drums   MIDI 90 / 91 / 92","空格 监听    ← → 速度    K 节拍    D 鼓机    MIDI 90 / 91 / 92";
    loop_short:"Enter Rec  P Stop  Y Undo  W WAV","Enter 录制  P 停止  Y 撤销  W 导出";
    loop_tip:"← → BPM   K Click   Del Clear   Esc","← → 速度   K 节拍   Del 清空   Esc";
    loop_empty:"Ready","待录制";
    loop_armed:"Waiting for bar","等待小节";
    loop_record:"Recording","录制中";
    loop_closing:"End at bar","小节末结束";
    loop_play:"Playing","播放中";
    loop_dub:"Overdub","叠录中";
    loop_stop:"Stopped","已停止";
    loop_delete:"Delete the loop before changing the recording tap.","先清空循环，再切换干湿录制位置";
    loop_save:"Press P to stop the loop before export.","请先按 P 停止循环再导出";
    loop_normal:"Return to forward 1× playback to overdub.","叠录前请切回正向原速";
    loop_saved:"Loop saved to takes","循环已保存至 takes";
    loop_bar:"Bar sync","小节同步";
    loop_free:"Free","自由录制";
    loop_dry:"Dry","干声";
    loop_wet:"Wet","湿声";
    loop_rev:"Reverse","反向";
    loop_fwd:"Forward","正向";
    loop_drums:"Drums off","关闭鼓机";
    loop_main:"Record / Dub","录制 / 叠录";
    loop_pause:"Stop","停止";
    loop_undo:"Undo / Redo","撤销 / 重做";
    loop_offline:"Space  Start monitoring","空格  开始监听";
    loop_limit:"30 s max  ·  Stop the loop with P and export before leaving monitoring.","最长 30 秒  ·  关闭监听前请按 P 停止循环并导出";


    // Board and help
    quit_button: " Q Quit ", " Q 退出 ";
    help_button: " ? Help ", " ? 帮助 ";
    modified: "  •  Edited", "  •  已调整";
    space: "Space", "空格";
    monitor: "Monitor", "监听";
    bypass: "Bypass", "旁通";
    ambience: "Space", "空间";
    echo: "Echo", "回声";
    mute: "Mute", "静音";
    space_short: "Space", "空格启停";
    switching: "Switching devices. Use arrows to skip ahead.", "正在切换设备，连按方向键可以跳过中间设备";
    muted: "Muted. Press M to unmute.", "软件输出已静音，按 M 恢复";
    bypassed: "Bypassed. Press B to restore effects.", "全局旁通中，按 B 恢复效果链";
    ampero_out: "Ampero phones use USB 01–02. P cycles outputs.", "Ampero 耳机默认监听 USB 01–02，按 P 切换";
    start_hint: "Lower volume, then Space to monitor.", "调低声卡音量后，按空格开始监听";
    ampero_in: "Ampero dry   L → CH 07    R → CH 08", "Ampero 干声   L → CH 07    R → CH 08";
    knob_hint: "Tab Select knob    [ ] Adjust    Enter Toggle    +/- Master", "Tab 选择旋钮    [ ] 调节    Enter 开关    +/- 总音量";
    knob_hint_short: "Tab Select   [ ] Adjust   Enter Toggle   +/- Vol", "Tab 选择   [ ] 调节   Enter 开关   +/- 音量";
    chain: "Chain", "效果链";
    library: "Library", "音色库";
    practice: "Practice", "练习";
    save: "Save", "保存";
    record: "Record", "录音";
    calibrate: "Calibrate", "校准";
    devices: "Devices", "设备";
    channels: "Channels", "通道";
    compact: "Compact", "精简";
    select: "Select", "选择";
    adjust: "Adjust", "调节";
    quit: "Quit", "退出";
    volume: "Volume", "音量";
    layout: "Layout", "布局";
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
    no_device: "No device", "未发现设备";
    amp_gain: "Amp gain", "箱头增益";
    drive_gain: "Drive gain", "过载增益";
    input_gain: "Input gain", "输入增益";
    brightness: "Brightness", "音色明暗";
    delay_reverb: "Delay + reverb", "延迟 + 混响";
    echo_level: "Echo level", "回声电平";
    master: "Master volume", "总音量";
    resize: "Resize terminal to 40 × 13 or larger", "请放大终端至 40 × 13";
    language_button: "F6 EN", "F6 中";
    language_help: "F6  Language", "F6  切换语言";

    // Session recovery
    recovery_title: "RECOVER SESSION", "恢复上次编辑";
    recovery_note: "An unfinished session was found.", "发现未正常退出的会话";
    recover_choice: "R   Restore edits", "R   恢复编辑";
    discard_choice: "D   Discard recovery copy", "D   丢弃恢复副本";
    defer_choice: "Q   Quit and keep the copy", "Q   退出并保留副本";
    recovered: "Edits restored. Monitoring is off.", "已恢复编辑，监听保持关闭";
    session_busy: "Another instance owns this session. Automatic saves are off.", "该会话已由其他实例打开，本次不会自动保存";
    recovery_pending: "Recovery pending. Start without a preset to review it. Session writes are off.", "存在恢复副本，请不带预设启动以查看。本次不会写入会话";
    recovery_read_only: "Recovered · read only · S to save", "已恢复，会话只读，按 S 另存预设";
    recovery_failed: "Recovery copy failed. Save your preset with S.", "恢复副本写入失败，请按 S 保存预设";

    // Audition, library collections and performance
    compare_title: "A/B   /   COMPARE", "A/B   /   音色对比";
    perf_title: "DSP   /   PERFORMANCE", "DSP   /   实时性能";
    match_label: "Match", "响度匹配";
    match_on: "N  Match ON", "N  匹配开启";
    match_off: "N  Match OFF", "N  匹配关闭";
    match_failed: "Loudness analysis failed", "响度分析失败";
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
    matching_detail: "Match reduces the louder side in the monitor only. Recordings retain their levels.", "仅衰减较响一侧的监听音量，录音保留原始电平。";
    synth_reference: "Plucked reference  ·  2 s", "合成拨弦参考  ·  2 秒";
    dry_reference: "Dry take  ·  first 6 s max", "干声参考  ·  最长取前 6 秒";
    trim: "Monitor trim", "监听补偿";
    estimate: "Estimated level", "估算响度";
    perf_keys: "Space Monitor   H or Esc Back", "空格 监听   H 或 Esc 返回";
    perf_detail: "P99 covers the last 256 active callbacks per stream. Queue fill is sampled after writing.", "P99 按每路最近 256 次活动回调计算。队列占用在每次写入后采样。";
    perf_idle: "Start monitoring for live statistics.", "启动监听后显示实时数据";
    dsp_time: "DSP time", "处理耗时";
    dsp_max: "Max DSP", "最大耗时";
    budget: "Block budget", "每块预算";
    fill: "Queue", "队列占用";
    dsp_note: "OUT is pre-limiter. POST is the protected bus before device routing.", "OUT 为限幅前峰值，POST 为送往输出队列的限幅后峰值。";
    callback_label: "CALLBACKS", "音频回调";
    levels_label: "LEVELS", "电平与限幅";
    input_time: "Input", "输入回调";
    output_time: "Output", "输出回调";
    red_label: "Reduction", "增益衰减";
    xrun_total: "Total", "累计次数";
    overflow: "Queue full", "队列写满";
    underflow: "Queue empty", "输出缺帧";
    device_xrun: "Device", "设备报告";
    xrun_short: "Full/Empty/Device", "写满/缺帧/设备";
    perf_short: "P99 over 256 active callbacks", "P99 统计最近 256 次活动回调";
    limit_warn: "Sustained limiting · lower MASTER", "持续限幅，请调低 MASTER";
    search_label: "Search", "搜索";
    shelf_all: "All", "全部";
    shelf_fav: "Favorites", "收藏";
    shelf_recent: "Recent", "最近";
    no_favorites: "Press * to add a favorite.", "按 * 加入收藏";
    no_recent: "Load an item to see it here.", "加载后会显示在这里";
    shelf_detail: "* Star   F All / Favorites / Recent", "* 收藏   F 全部 / 收藏 / 最近";
    session_invalid: "Invalid session file", "会话文件无效";
    route_missing: "Saved route unavailable. Check devices and levels before monitoring.", "上次的设备或通道不可用，开始监听前请检查设备和电平";
    help_compare: "Compare / match / DSP", "对比 / 响度匹配 / 性能";
    help_history: "Undo / redo", "撤销 / 重做";
    scenes_title: "SCENES   /   LIVE SET", "SCENES   /   演奏场景";
    scenes_button: "V Scenes", "V 场景";
    scene_empty: "Empty · W to store", "空场景 · W 写入";
    scene_ready: "STORED", "已存储";
    scene_live: "CURRENT", "当前音色";
    scene_store: "W  Store", "W  写入";
    scene_clear: "Del  Clear", "Del  清空";
    scene_seed: "D  Create trio", "D  生成三场景";
    scene_on: "P  Trails ON", "P  尾音开";
    scene_off: "P  Trails OFF", "P  尾音关";
    scene_isolated: "A/B isolated", "A/B 隔离";
    scene_keys: "← → Select   1–3 Recall   W Store   Del Clear   S Save preset   Esc Back", "← → 选择    1–3 切换    W 写入    Del 清空    S 保存预设    Esc 返回";
    scene_short: "1–3 Recall  W Store  P Trails  Esc", "1–3 切换  W 写入  P 尾音  Esc 返回";
    scene_hint: "F10–F12 Recall   [ ] Set CC   Z Learn   U Unbind", "F10–F12 切换场景    [ ] 设 CC    Z 学习    U 解绑";
    cc_conflict: "CC in use. Unbind it first.", "此 CC 已占用，请先解绑";
    cc_first: "Learn a parameter with Z first.", "请先用 Z 为参数学习 CC";
    cc_range: "Y Heel   ⇧Y Toe   U Unbind", "Y 踏板起点   ⇧Y 终点   U 解绑";
    scene_mini: "F10–12  [ ] CC  Z Learn  U Clear CC", "F10–12 切换  [ ] CC  Z 学习  U 解绑";
    scene_start: "D Create trio  W Store current tone", "D 生成三场景  W 写入当前音色";
    scene_new: "D creates Clean, Rhythm and Lead from this rig. W stores the current settings.", "D 从当前音色生成清音、节奏和主音场景，W 单独写入当前设置。";
    scene_keep: "Clear all slots before creating a new trio.", "请先清空三个场景再重新生成";
    scene_help: "Scenes / recall", "场景 / 切换";
    // Signal chain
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
    insert: "+ Add", "+ 插入";
    release: "Drop", "松开放置";
    moving: "Moving", "移动中";
    mix_idle: "B mix · inactive", "B mix · 待启用";
    remove: "D Remove", "D 移除";
    a_only: "A ONLY · B inactive", "A ONLY  ·  B 待启用";
    dynamics: "Dynamics", "动态";
    drives: "Drive", "驱动";
    amps: "Amps", "箱头";
    tone: "Tone", "音色";
    modulation: "Modulation", "调制";
    delays: "Delay", "延迟";
    effects: "Effects", "效果";

    // Library, save, calibration and practice
    library_title: "LOCAL LIBRARY", "LIBRARY   /   本地音色库";
    add_title: "ADD EFFECT", "ADD EFFECT   /   添加模块";
    save_title: "SAVE PRESET", "SAVE AS   /   保存预设";
    gain_title: "GAIN CALIBRATION", "GAIN   /   电平校准";
    jam_title: "PRACTICE", "PRACTICE   /   练习室";
    add_keys: "↑↓ Select   Enter Add   Esc Back", "↑↓ 选择   Enter 添加   Esc 返回";
    add_detail: "Insert after the selected effect.", "新模块将插入当前模块之后";
    search_keys: "↑↓ Select   Enter Load   Esc Clear", "↑↓ 选择   Enter 加载   Esc 清除搜索";
    search_detail: "Separate search terms with spaces.", "多个关键词用空格分隔";
    library_keys: "←→ Category  ↑↓ Select  / Search  Enter Load  Esc Back", "←→ 分类   ↑↓ 选择   / 搜索   Enter 加载   Esc 返回";
    library_detail: "V Target lane  U Refresh  Dry takes play through the chain.", "V 目标路径   U 刷新   干声录音会送入当前效果链";
    play_normally: "Play normally for 3 seconds…", "请用平时的力度弹奏 3 秒…";
    gain_keys: "I Input gain   G Preset level   Esc Cancel", "I 输入增益   G 预设音量   Esc 取消";
    gain_detail: "Apply one change at a time. Input gain affects drive. Measure again.", "每次应用一项。输入增益会影响失真量，调整后请重新测量。";
    local_library: "Local library", "本地音色库";
    save_keys: "Enter Save   Tab Target   Delete Clear   Esc Back", "Enter 保存   Tab 目标   Delete 清空   Esc 返回";
    overwrite: "Press Enter again to overwrite.", "目标已存在，再按 Enter 覆盖";
    name_hint: "Name your preset using letters, digits, spaces, - or _", "输入名称，可使用中文、空格、数字、- 或 _";
    jam_keys: "K Click  H Tap  T Tuner  R Record  Y Reamp  L Files  ↑↓ Select  ←→ Adjust  Esc Back", "K 节拍   H 打拍   T 调音   R 录音   Y 重放干声   L 文件   ↑↓ 选择   ←→ 调节   Esc 返回";
    jam_detail: "Enter Play/pause   [ ] Seek   A B Region   O Loop   C Clear", "Enter 播放   [ ] 跳转   A B 区间   O 循环   C 清除";
    no_results: "No matches", "无匹配结果";
    empty_dir: "Add files here, then press U to refresh.", "目录为空，放入文件后按 U 刷新";
    clean: "Bright clean", "明亮清音";
    crunch: "Classic overdrive", "经典过载";
    lead: "Lead · dual echo", "主音 · 双回声";
    space_preset: "Wide ambience", "宽阔空间";
    strike: "2204 · dual delay · hall", "2204 · 双延迟 · 音乐厅";
    bass: "Bass · parallel DI", "贝斯 · 并联直通";
    glass: "Clean chorus", "清音合唱";
    heavy: "Heavy distortion", "重型失真";
    swell: "Tremolo · long reverb", "摇音 · 长混响";
    dual: "Two amps · stereo", "双箱头 · 立体声";
    tuner_stopped: "Press Space to monitor and tune.", "等待单音  ·  请先开启监听";
    tuner_off: "T   Enable tuner", "T   开启调音器";
    select_track: "L  Choose a backing track or take", "L  选择伴奏或录音";
    decoding: "Decoding track…", "正在解码伴奏…";
    mark_region: "Enter Play/pause   A B Set region", "Enter  播放 / 暂停     A B  标记区间";
    load_record: "L  Load track     R  Record guitar", "L  载入伴奏     R  录制吉他";
    track_hint: "L  Load track    ·    Y  Reamp last take", "L  选择伴奏    ·    Y  重放最近的干声";
    tune_note: "Play one note at a time.", "请弹奏单音";
    library_narrow: "←→ Tabs  ↑↓ Pick  / Find  Enter Load", "←→ 分类  ↑↓ 选择  / 搜索  Enter 载入";
    library_tip: "V Lane   U Refresh   Esc Back", "V 路径   U 刷新   Esc 返回";
    save_narrow: "Enter Save  Tab Target  Del Clear", "Enter 保存  Tab 目标  Del 清空";
    name_narrow: "Name the preset. Esc cancels.", "输入预设名，Esc 取消";
    gain_narrow: "I Input   G Level   Esc Cancel", "I 输入   G 音量   Esc 取消";
    gain_tip: "Measure again after changing gain.", "调整输入增益后请重新测量";
    jam_narrow: "K Click H Tap T Tune R Rec Y Reamp", "K 节拍 H 打拍 T 调音 R 录音 Y 干声";
    jam_tip: "Enter Play  A B Loop  ↑↓ Pick  ←→ Edit", "Enter 播放 A B 循环 ↑↓ 选择 ←→ 调节";

    // Interaction feedback
    turn_off_bypass: "Turn off global bypass first.", "请先关闭全局旁通";
    monitor_calibrate: "Press Space to monitor before calibrating.", "按空格开启监听后再校准";
    weak_signal: "Signal too low. Measure again.", "信号太弱，请重新测量";
    measuring: "Waiting for a measurement…", "等待测量";
    input_problem: "Input is too low or clipped. Check interface gain.", "输入太弱或已削波，检查声卡增益";
    pedal_limit: "This board already has 32 effects.", "已达到 32 个效果模块上限";
    append_hint: "Click an effect below to add it to the end of this lane.", "点击下方效果器，添加到这条路径的末尾";
    monitor_record: "Press Space to monitor before recording.", "按空格开始监听后才能录音";
    midi_disabled: "Use --midi-list to find a port, then --midi PORT to enable it.", "用 --midi-list 查看设备，用 --midi 编号启用";
    midi_learn: "Turn a MIDI knob or press a footswitch. Any key cancels.", "请转动 MIDI 旋钮或踩下踏板，任意键取消";
    no_file: "No matching file.", "没有匹配的文件";
    busy_loading: "Wait for the current track to load.", "请等待当前文件加载完成";
    decoder_error: "Track decoder stopped unexpectedly.", "解码线程异常";
    record_first: "Record a take, then press Y to reamp it.", "录音后按 Y 重放干声";
    finish_take: "Press R to finish recording first.", "先按 R 完成录音";
    monitor_first: "Press Space to start monitoring.", "请先按空格开始监听";
    choose_track: "Press L to choose a track or take.", "按 L 选择伴奏或录音";

    // Command line
    need_terminal: "Run in an interactive terminal or use --help, --list or --render.", "请在交互终端运行，或使用 --help / --list / --render";
    factory_range: "Choose one factory preset from 1 to 10.", "请选择一个内置音色 1..10";
    rate_range: "Choose 44100, 48000 or 96000 Hz.", "请选择 44100 / 48000 / 96000 Hz";
    buffer_range: "Choose 64, 128, 256 or 512 frames.", "请选择 64 / 128 / 256 / 512 帧";
    midi_port: "Use a port number from --midi-list.", "请使用 --midi-list 列出的端口编号";
    taps: "taps", "点";
    peak: "peak", "峰值";
    import_alone: "Use --import alone or with --home.", "--import 请单独使用，可搭配 --home";
    preset_source: "Choose one preset source. Only STRIKE accepts --nam or --ir overrides.", "请选择一种音色来源。仅 STRIKE 可叠加 --nam 或 --ir。";
    peak_warning: "Peak exceeds 0 dBFS. Lower playback volume or reduce --gain and render again.", "峰值超过 0 dBFS，播放前请降低音量，或用 --gain 降低导出增益。";
}

messages! {
    resume_error(error: impl Display): "Resume failed · Autosave off · {error}", "恢复失败 · 已停用自动保存 · {error}";
    history(undo: usize, redo:usize): "Ctrl+Z Undo {undo}    Ctrl+Y Redo {redo}", "Ctrl+Z 撤销 {undo}    Ctrl+Y 重做 {redo}";
    level_gap(value:f32): "Level difference  {value:.1} LU", "原始响度差  {value:.1} LU";
    master_range(limit: i32): "Master volume ±{limit} dB", "调节总音量 ±{limit} dB";
    tiny_title(state: &str): "{state}  RIFFLUMEN   Q Quit", "{state}  RIFFLUMEN   Q 退出";
    drop_target(lane: &str, position: usize): "{lane}   Slot {position:02}   ·   Drop here", "{lane}   第 {position:02} 位   ·   松开放置";
    cal_input(old: i16, new: String): "I  Input gain   {old:+} → {new}", "I  输入增益   {old:+} → {new}";
    cal_level(old: i16, new: String): "G  Preset level   {old:+} → {new}", "G  预设音量   {old:+} → {new}";
    user_slot(slot: usize): "Plug-in User {slot}", "插件 User {slot}";
    insert_at(lane: &str, pos: usize): "{lane}  Insert {pos:02}", "{lane}  插入 {pos:02}";
    replace_at(lane: &str, pos: usize): "{lane}  Replace {pos:02}", "{lane}  替换 {pos:02}";
    results(count: usize): "Results {count}", "{count} 项";
    home_readonly(error: impl Display): "Cannot write to library · {error}", "音色库不可写 · {error}";
    saved(path: impl Display): "Saved  {path}", "已保存  {path}";
    saved_slot(slot: usize): "Saved to User {slot} · Reload the plug-in to apply", "已写入插件 User {slot} · 重新载入插件后生效";
    saved_take(seconds: f32): "Saved dry and wet takes  ·  {seconds:.1} s  ·  L → TAKES", "已保存干声与效果声  ·  {seconds:.1} s  ·  L → TAKES";
    expression(heel:i16,toe:i16): "Expression  {heel} → {toe}   ·   Y Heel   ⇧Y Toe", "表情踏板  {heel} → {toe}   ·   Y 起点   ⇧Y 终点";
    bound_cc(number: u8): "Mapped CC {number} · S saves the preset", "已绑定 CC {number} · S 保存到预设";
    loaded(name: &str, trim: i16): "Loaded {name} · {trim:+} dB", "已载入 {name} · {trim:+} dB";
    repeated_ir(count: usize, taps: usize): " · {count} × {taps} taps · X to adjust Dedup", " · 原文件重复 {count} × {taps} 点 · X 页可调 Dedup";
    invalid_choice(kind: &str, options: String): "Choose a value for {kind} from {options}.", "{kind} 请选择 {options}";
    missing_arg(option: impl Display): "{option} requires a value.", "{option} 需要参数";
    gain_range(limit: i32): "--gain requires an integer from -{limit} to +{limit}.", "--gain 需要 -{limit} 到 +{limit} 之间的整数";
    unknown_arg(option: impl Display): "Unknown option {option}. See --help.", "未知参数 {option}，请查看 --help";
    imported(path: impl Display): "Imported {path}", "已导入 {path}";
    packed(path: impl Display): "Packed {path}", "已打包 {path}";
    no_effect(name: &str): "This preset has no {name} effect.", "当前音色没有 {name} 模块";
}
