mod tui;

use rifflumen::{
    audio,
    dsp::db,
    library, midi,
    preset::{factory, Kind, Preset, FACTORY},
    session::MASTER_LIMIT_DB,
    wav, Format, Rack, Result,
};
use std::{env, path::PathBuf};

fn print_help() {
    println!("RiffLumen · 吉他与贝斯综合效果器

  rifflumen [--factory 1..10 | --preset board.json | --nam amp.nam --ir cab.wav]
  rifflumen --strike [--nam head.nam] [--ir cab.wav]
  rifflumen --list | --catalog | --midi-list
  rifflumen --midi 0   （在效果链里按 Z 学习 CC，Shift+Z 学习开关）
  rifflumen --factory 7 --export-preset glass.json
  rifflumen --preset board.json --pack MyRig
  rifflumen --import MyRig [--home 音色库]
  rifflumen --render INPUT.wav OUTPUT.wav [--preset board.json] [--stereo]

空格监听，1–9 / 0 选音色，F2–F5 选用户槽位，Tab 选旋钮，[ ] 调参数，Enter 开关模块。
X 效果链，L 音色库，S 保存，J 练习，T 调音，R 录音，? 帮助。
B 旁通，E 回声，M 静音。↑↓ / ←→ 切换设备，C / P 切换通道，Q 退出。
--strike   A00-1 风格八模块，可用 --nam 替换箱头、--ir 替换箱体
--nam-engine auto|fast|reference   Fast 使用 Fasttanh，默认 Auto
--ir-length full|8192|2048|512     按目标采样率限制 IR 点数，默认完整
--ir-dedup     仅保留 IR 中完全重复的首段
--inspect-ir FILE.wav   检查原始 IR 的重复段
--crunch   经典过载，与文件音色互斥
--echo     开启空间效果
--rate     44100 / 48000 / 96000 Hz，默认 48000，离线输入与 NAM 需匹配，IR 自动转换
--buffer   64 / 128 / 256 / 512 帧，默认 128
--gain     输出增益（整数 dB，-{MASTER_LIMIT_DB} 到 +{MASTER_LIMIT_DB}），监听和离线导出默认均为 0 dB
--pack     将预设和引用的 NAM / IR 保存到新文件夹\n--import   校验并导入打包的音色文件夹\n--home     音色库根目录，也可以设置 RIFFLUMEN_HOME
--track    启动时加载伴奏 WAV / MP3 / FLAC / Ogg / M4A（按空格监听，J 打开练习）
--render   WAV 离线转制，默认干声。32 位浮点，无监听限幅，保留尾音，不覆盖已有文件
--stereo   离线导出双声道，默认混合为单声道");
}

struct Settings {
    rate: u32,
    size: usize,
    gain_db: i32,
    home: PathBuf,
    track: Option<PathBuf>,
    midi: Option<usize>,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            rate: 48000,
            size: 128,
            gain_db: 0,
            home: library::home(),
            track: None,
            midi: None,
        }
    }
}
impl Settings {
    fn format(&self) -> Format {
        Format {
            rate: self.rate,
            size: self.size,
        }
    }
}

fn choice(kind: Kind, index: usize, raw: &std::ffi::OsStr) -> Result<i16> {
    let options = kind.choices(index);
    options
        .iter()
        .position(|s| s.eq_ignore_ascii_case(&raw.to_string_lossy()))
        .map(|n| n as i16)
        .ok_or_else(|| format!("{} 请选择 {}", kind.name(), options.join(" / ")).into())
}

fn run() -> Result<()> {
    let mut settings = Settings::default();
    let (mut nam, mut ir, mut preset, mut export, mut render) = (None, None, None, None, None);
    let (mut pack, mut import) = (None, None);
    let mut selected = None;
    let (mut echo, mut stereo) = (false, false);
    let (mut engine, mut length, mut dedup) = (None, None, None);
    let mut args = env::args_os().skip(1);
    while let Some(arg) = args.next() {
        let mut next = || {
            args.next()
                .ok_or_else(|| format!("{} 需要参数", arg.to_string_lossy()))
        };
        match arg.to_str() {
            Some("-h" | "--help") => {
                print_help();
                return Ok(());
            }
            Some("-V" | "--version") => {
                println!("RiffLumen {}", env!("CARGO_PKG_VERSION"));
                return Ok(());
            }
            Some("--catalog") => {
                for (i, name) in FACTORY.iter().enumerate() {
                    println!("{:2}  {name}", i + 1);
                }
                for kind in Kind::ALL {
                    let params = kind
                        .parameters()
                        .iter()
                        .enumerate()
                        .map(|(i, p)| {
                            let options = kind.choices(i);
                            if options.is_empty() {
                                format!("{} {}..{} {}", p.name, p.min, p.max, p.unit)
                            } else {
                                format!("{} {}", p.name, options.join("|"))
                            }
                        })
                        .collect::<Vec<_>>()
                        .join("  /  ");
                    println!("{:16} {params}", kind.name());
                }
                return Ok(());
            }
            Some("--midi-list") => {
                for (i, name) in midi::ports()?.iter().enumerate() {
                    println!("{i}  {}", name.escape_default());
                }
                return Ok(());
            }
            Some("--midi") => settings.midi = Some(next()?.to_string_lossy().parse()?),
            Some("--list") => {
                let (inputs, outputs) = audio::devices()?;
                for (kind, devices) in [("IN", inputs), ("OUT", outputs)] {
                    for device in devices {
                        println!("{kind:3}  {:2} ch  {}", device.channels, device.name);
                    }
                }
                return Ok(());
            }
            Some("--factory" | "--crunch" | "--strike") => {
                let n = match arg.to_str() {
                    Some("--crunch") => 2,
                    Some("--strike") => 5,
                    _ => next()?.to_string_lossy().parse::<usize>()?,
                };
                if !(1..=FACTORY.len()).contains(&n) || selected.is_some() {
                    return Err("请选择一个内置音色 1..10".into());
                }
                selected = Some(n - 1);
            }
            Some("--nam") => nam = Some(PathBuf::from(next()?)),
            Some("--ir") => ir = Some(PathBuf::from(next()?)),
            Some("--inspect-ir") => {
                let rifflumen::IrInfo { rate, taps, period } =
                    rifflumen::inspect_ir(std::path::Path::new(&next()?))?;
                println!(
                    "{rate} Hz  ·  {taps} taps  ·  {} × {period} taps",
                    taps / period
                );
                return Ok(());
            }
            Some("--nam-engine") => engine = Some(choice(Kind::Nam, 2, &next()?)?),
            Some("--ir-length") => length = Some(choice(Kind::Ir, 1, &next()?)?),
            Some("--ir-dedup") => dedup = Some(1),
            Some("--preset") => preset = Some(PathBuf::from(next()?)),
            Some("--pack") => pack = Some(PathBuf::from(next()?)),
            Some("--import") => import = Some(PathBuf::from(next()?)),
            Some("--export-preset") => export = Some(PathBuf::from(next()?)),
            Some("--track") => settings.track = Some(next()?.into()),
            Some("--home") => settings.home = next()?.into(),
            Some("--echo") => echo = true,
            Some("--stereo") => stereo = true,
            Some("--rate") => settings.rate = next()?.to_string_lossy().parse()?,
            Some("--buffer") => settings.size = next()?.to_string_lossy().parse()?,
            Some("--gain") => {
                let db = next()?.to_string_lossy().parse()?;
                if !(-MASTER_LIMIT_DB..=MASTER_LIMIT_DB).contains(&db) {
                    return Err(format!(
                        "--gain 需要 -{MASTER_LIMIT_DB} 到 +{MASTER_LIMIT_DB} 之间的整数"
                    )
                    .into());
                }
                settings.gain_db = db;
            }
            Some("--render") => render = Some((PathBuf::from(next()?), PathBuf::from(next()?))),
            _ => return Err(format!("未知参数 {}，请查看 --help", arg.to_string_lossy()).into()),
        }
    }
    if !matches!(settings.rate, 44100 | 48000 | 96000) {
        return Err("请选择 44100 / 48000 / 96000 Hz".into());
    }
    settings.format().validate()?;
    let external = nam.is_some() || ir.is_some();
    if let Some(dir) = import {
        if external
            || engine.is_some()
            || length.is_some()
            || dedup.is_some()
            || selected.is_some()
            || preset.is_some()
            || export.is_some()
            || pack.is_some()
            || render.is_some()
            || settings.track.is_some()
        {
            return Err("--import 请单独使用，可搭配 --home".into());
        }
        println!(
            "已导入 {}",
            library::sharing::import(&dir, &settings.home)?.display()
        );
        return Ok(());
    }
    let strike = selected == Some(4);
    if [external && !strike, selected.is_some(), preset.is_some()]
        .into_iter()
        .filter(|v| *v)
        .count()
        > 1
    {
        return Err("请选择一种音色来源。仅 STRIKE 可叠加 --nam 或 --ir。".into());
    }
    let mut board = if let Some(file) = preset {
        library::load(&file)?
    } else if let Some(index) = selected {
        factory(index)
    } else if external || render.is_some() {
        Preset::external(nam.as_deref(), ir.as_deref(), echo)
    } else {
        factory(1)
    };
    // Standalone IR files retain their raw gain for export. Replacement
    // cabinets in a STRIKE rig use the same peak trim as the editor.
    if strike || (render.is_none() && export.is_none() && pack.is_none()) {
        let head = nam.filter(|_| strike);
        for (kind, file) in [(Kind::Nam, head), (Kind::Ir, ir)] {
            if let Some(path) = file {
                rifflumen::editor::load_asset(
                    &mut board,
                    0,
                    rifflumen::editor::AssetTarget::Auto,
                    kind,
                    path,
                    settings.rate,
                )?;
            }
        }
    }
    for (kind, index, value) in [
        (Kind::Nam, 2, engine),
        (Kind::Ir, 1, length),
        (Kind::Ir, 2, dedup),
    ] {
        if let Some(value) = value {
            let mut found = false;
            for fx in board.lanes.iter_mut().flatten().filter(|p| p.kind == kind) {
                fx.values[index] = value;
                found = true;
            }
            if !found {
                return Err(format!("当前音色没有 {} 模块", kind.name()).into());
            }
        }
    }
    if echo && !rifflumen::editor::Macro::Space.read(&board).1 {
        rifflumen::editor::Macro::Space.change(&mut board, None)?;
    }
    if let Some(dir) = pack {
        println!("已打包 {}", library::sharing::pack(&board, &dir)?.display());
        if render.is_none() && export.is_none() {
            return Ok(());
        }
    }
    if let Some(path) = export {
        library::save(&board, &path, false)?;
        if render.is_none() {
            return Ok(());
        }
    }
    if let Some((input, output)) = render {
        let rack = Rack::prepare(&board, settings.format())?;
        let peak = wav::render(rack, &input, &output, db(settings.gain_db as f32), stereo)?;
        println!(
            "{}  ·  {} Hz  ·  {:.1} dBFS peak",
            output.display(),
            settings.rate,
            20. * peak.log10()
        );
        if peak > 1. {
            eprintln!("峰值超过 0 dBFS，播放前请降低音量，或用 --gain 降低导出增益。");
        }
        return Ok(());
    }
    tui::run(settings, board)
}

fn main() -> std::process::ExitCode {
    match run() {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("RiffLumen: {e}");
            std::process::ExitCode::FAILURE
        }
    }
}
