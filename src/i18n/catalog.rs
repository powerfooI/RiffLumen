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
    list_full:"Setlist full (24 rigs or 1 MiB).","曲目已满，最多 24 项或 1 MiB";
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
    loop_empty:"Ready","待录制";
    loop_armed:"Waiting for bar","等待小节";
    loop_record:"Recording","录制中";
    loop_closing:"End at bar","小节末结束";
    loop_play:"Playing","播放中";
    loop_dub:"Overdub","叠录中";
    loop_stop:"Stopped","已停止";
    loop_delete:"Delete the loop before changing the recording tap.","先清空循环，再切换干湿录制位置";
    loop_normal:"Return to forward 1× playback to overdub.","叠录前请切回正向原速";
    loop_saved:"Loop saved to takes","循环已保存至 takes";
    loop_bar:"Bar sync","小节同步";
    loop_free:"Free","自由录制";
    loop_dry:"Dry","干声";
    loop_wet:"Wet","湿声";
    loop_rev:"Reverse","反向";
    loop_fwd:"Forward","正向";
    loop_drums:"Drums off","关闭鼓机";
    loop_main:"Record or dub","录制或叠录";
    loop_pause:"Stop","停止";
    loop_undo:"Undo or redo","撤销或重做";

    monitor: "Monitor", "监听";
    bypass: "Bypass", "旁通";
    ambience: "Space", "空间";
    echo: "Echo", "回声";
    mute: "Mute", "静音";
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
    no_device: "No device", "未发现设备";
    no_asio: "No ASIO device", "未发现 ASIO 设备";
    asio_help: "Connect the interface and install its 64-bit ASIO driver, then restart.", "请连接声卡，安装厂商的 64 位 ASIO 驱动，然后重启应用。";
    amp_gain: "Amp gain", "箱头增益";
    drive_gain: "Drive gain", "过载增益";
    input_gain: "Input gain", "输入增益";
    brightness: "Brightness", "音色明暗";
    delay_reverb: "Delay + reverb", "延迟 + 混响";
    echo_level: "Echo level", "回声电平";
    master: "Master volume", "总音量";

    recovery_title: "RECOVER SESSION", "恢复上次编辑";
    recovery_note: "An unfinished session was found.", "发现未正常退出的会话";
    recovered: "Edits restored. Monitoring is off.", "已恢复编辑，监听保持关闭";
    session_busy: "Another instance owns this session. Automatic saves are off.", "该会话已由其他实例打开，本次不会自动保存";
    recovery_pending: "Recovery pending. Start without a preset to review it. Session writes are off.", "存在恢复副本，请不带预设启动以查看。本次不会写入会话";

    match_label: "Match", "响度匹配";
    match_failed: "Loudness analysis failed", "响度分析失败";
    matching_detail: "Match reduces the louder side in the monitor only. Recordings retain their levels.", "仅衰减较响一侧的监听音量，录音保留原始电平。";
    synth_reference: "Plucked reference  |  2 s", "合成拨弦参考  |  2 秒";
    dry_reference: "Dry take  |  first 6 s max", "干声参考  |  最长取前 6 秒";
    trim: "Monitor trim", "监听补偿";
    estimate: "Estimated level", "估算响度";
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
    xrun_short: "Full  Empty  Device", "写满  缺帧  设备";
    perf_short: "P99 over 256 active callbacks", "P99 统计最近 256 次活动回调";
    limit_warn: "Sustained limiting, lower MASTER", "持续限幅，请调低 MASTER";
    search_label: "Search", "搜索";
    shelf_all: "All", "全部";
    shelf_fav: "Favorites", "收藏";
    shelf_recent: "Recent", "最近";
    no_recent: "Load an item to see it here.", "加载后会显示在这里";
    session_invalid: "Invalid session file", "会话文件无效";
    route_missing: "Saved route unavailable. Check devices and levels before monitoring.", "上次的设备或通道不可用，开始监听前请检查设备和电平";
    scene_ready: "STORED", "已存储";
    scene_live: "CURRENT", "当前音色";
    scene_isolated: "A/B isolated", "A/B 隔离";
    cc_conflict: "CC in use. Unbind it first.", "此 CC 已占用，请先解绑";
    scene_keep: "Clear all slots before creating a new trio.", "请先清空三个场景再重新生成";

    insert: "+ Add", "+ 插入";
    release: "Drop", "松开放置";
    moving: "Moving", "移动中";
    mix_idle: "B mix (inactive)", "B mix（待启用）";
    a_only: "A ONLY (B inactive)", "A ONLY（B 待启用）";
    dynamics: "Dynamics", "动态";
    drives: "Drive", "驱动";
    amps: "Amps", "箱头";
    tone: "Tone", "音色";
    modulation: "Modulation", "调制";
    delays: "Delay", "延迟";
    effects: "Effects", "效果";

    add_detail: "Insert after the selected effect.", "新模块将插入当前模块之后";
    search_detail: "Separate search terms with spaces.", "多个关键词用空格分隔";
    play_normally: "Play normally for 3 seconds…", "请用平时的力度弹奏 3 秒…";
    gain_detail: "Apply one change at a time. Input gain affects drive. Measure again.", "每次应用一项。输入增益会影响失真量，调整后请重新测量。";
    local_library: "Local library", "本地音色库";
    name_hint: "Name your preset using letters, digits, spaces, - or _", "输入名称，可使用中文、空格、数字、- 或 _";
    no_results: "No matches", "无匹配结果";
    clean: "Bright clean", "明亮清音";
    crunch: "Classic overdrive", "经典过载";
    lead: "Lead with dual echo", "双回声主音";
    space_preset: "Wide ambience", "宽阔空间";
    strike: "2204   Dual delay   Hall", "2204   双延迟   音乐厅";
    bass: "Bass with parallel DI", "贝斯并联直通";
    glass: "Clean chorus", "清音合唱";
    heavy: "Heavy distortion", "重型失真";
    swell: "Tremolo with long reverb", "摇音与长混响";
    dual: "Stereo dual amps", "立体声双箱头";
    decoding: "Decoding track…", "正在解码伴奏…";
    tune_note: "Play one note at a time.", "请弹奏单音";
    gain_tip: "Measure again after changing gain.", "调整输入增益后请重新测量";

    turn_off_bypass: "Turn off global bypass first.", "请先关闭全局旁通";
    weak_signal: "Signal too low. Measure again.", "信号太弱，请重新测量";
    measuring: "Waiting for a measurement…", "等待测量";
    input_problem: "Input is too low or clipped. Check interface gain.", "输入太弱或已削波，检查声卡增益";
    pedal_limit: "This board already has 32 effects.", "已达到 32 个效果模块上限";
    append_hint: "Click an effect below to add it to the end of this lane.", "点击下方效果器，添加到这条路径的末尾";
    no_file: "No matching file.", "没有匹配的文件";
    busy_loading: "Wait for the current track to load.", "请等待当前文件加载完成";
    decoder_error: "Track decoder stopped unexpectedly.", "解码线程异常";

    factory_range: "Choose one factory preset from 1 to 10.", "请选择一个内置音色 1..10";
    rate_range: "Choose 44100, 48000 or 96000 Hz.", "请选择 44100、48000 或 96000 Hz";
    buffer_range: "Choose 64, 128, 256 or 512 frames.", "请选择 64、128、256 或 512 帧";
    taps: "taps", "点";
    peak: "peak", "峰值";
}

messages! {
    resume_error(error: impl Display): "Resume failed. Autosave off. {error}", "恢复失败，已停用自动保存。{error}";
    level_gap(value:f32): "Level difference  {value:.1} LU", "原始响度差  {value:.1} LU";
    master_range(limit: i32): "Master volume ±{limit} dB", "调节总音量 ±{limit} dB";
    drop_target(lane: &str, position: usize): "{lane}   Slot {position:02}   |   Drop here", "{lane}   第 {position:02} 位   |   松开放置";
    user_slot(slot: usize): "Plug-in User {slot}", "插件 User {slot}";
    insert_at(lane: &str, pos: usize): "{lane}  Insert {pos:02}", "{lane}  插入 {pos:02}";
    replace_at(lane: &str, pos: usize): "{lane}  Replace {pos:02}", "{lane}  替换 {pos:02}";
    results(count: usize): "Results {count}", "{count} 项";
    home_readonly(error: impl Display): "Cannot write to library. {error}", "音色库不可写。{error}";
    saved(path: impl Display): "Saved  {path}", "已保存  {path}";
    saved_slot(slot: usize): "Saved to User {slot}. Reload the plug-in to apply.", "已写入插件 User {slot}，重新载入插件后生效";
    loaded(name: &str, trim: i16): "Loaded {name} ({trim:+} dB)", "已载入 {name}（{trim:+} dB）";
    invalid_choice(kind: &str, options: String): "Choose a value for {kind} from {options}.", "{kind} 请选择 {options}";
    imported(path: impl Display): "Imported {path}", "已导入 {path}";
    packed(path: impl Display): "Packed {path}", "已打包 {path}";
    no_effect(name: &str): "This preset has no {name} effect.", "当前音色没有 {name} 模块";
}
