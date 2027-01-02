mod doctor;
mod terminal_text;
mod tui;

use rifflumen::{
    audio,
    dsp::db,
    i18n::Language,
    library, midi,
    persistence::Overrides,
    preset::{factory, Kind, Preset, FACTORY},
    session::MASTER_LIMIT_DB,
    wav, Format, Rack, Result,
};
use std::{env, path::PathBuf};
use terminal_text::TerminalText;

struct Settings {
    explicit: Overrides,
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
            explicit: Overrides::default(),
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

fn choice(lang: Language, kind: Kind, index: usize, raw: &std::ffi::OsStr) -> Result<i16> {
    let options = kind.choices(index);
    options
        .iter()
        .position(|s| s.eq_ignore_ascii_case(&raw.to_string_lossy()))
        .map(|n| n as i16)
        .ok_or_else(|| lang.invalid_choice(kind.name(), options.join(", ")).into())
}

fn run() -> Result<()> {
    let mut settings = Settings::default();
    let language = env::var("RIFFLUMEN_LANG")
        .ok()
        .and_then(|tag| Language::parse(&tag).ok());
    settings.explicit.language = language.is_some();
    let mut lang = language.unwrap_or_default();
    let mut help = false;
    let mut doctor = false;
    let mut seconds = None;
    let (mut nam, mut ir, mut preset, mut export, mut render) = (None, None, None, None, None);
    let (mut pack, mut import) = (None, None);
    let mut selected = None;
    let (mut echo, mut stereo) = (false, false);
    let (mut engine, mut length, mut dedup) = (None, None, None);
    let mut args = env::args_os().skip(1);
    while let Some(arg) = args.next() {
        let mut next = || {
            args.next()
                .ok_or_else(|| lang.missing_arg(arg.to_string_lossy()))
        };
        match arg.to_str() {
            Some("doctor" | "--doctor") => doctor = true,
            Some("--seconds") => seconds = Some(next()?.to_string_lossy().parse::<usize>()?),
            Some("-h" | "--help") => help = true,
            Some("--lang") => {
                lang = terminal_text::cli_language(&next()?.to_string_lossy())?;
                settings.explicit.language = true;
            }
            Some(flag) if flag.starts_with("--lang=") => {
                lang = terminal_text::cli_language(&flag[7..])?;
                settings.explicit.language = true;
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
                        .join("    ");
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
            Some("--midi") => {
                settings.midi = Some(
                    next()?
                        .to_string_lossy()
                        .parse()
                        .map_err(|_| lang.midi_port())?,
                )
            }
            Some("--list") => {
                let (inputs, outputs) = audio::devices()?;
                #[cfg(windows)]
                if inputs.is_empty() && outputs.is_empty() {
                    println!("{}  {}", lang.no_asio(), lang.asio_help());
                }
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
                    _ => next()?
                        .to_string_lossy()
                        .parse::<usize>()
                        .map_err(|_| lang.factory_range())?,
                };
                if !(1..=FACTORY.len()).contains(&n) || selected.is_some() {
                    return Err(lang.factory_range().into());
                }
                selected = Some(n - 1);
            }
            Some("--nam") => nam = Some(PathBuf::from(next()?)),
            Some("--ir") => ir = Some(PathBuf::from(next()?)),
            Some("--inspect-ir") => {
                let rifflumen::IrInfo { rate, taps, period } =
                    rifflumen::inspect_ir(std::path::Path::new(&next()?))?;
                let unit = lang.taps();
                println!(
                    "{rate} Hz  |  {taps} {unit}  |  {} × {period} {unit}",
                    taps / period
                );
                return Ok(());
            }
            Some("--nam-engine") => engine = Some(choice(lang, Kind::Nam, 2, &next()?)?),
            Some("--ir-length") => length = Some(choice(lang, Kind::Ir, 1, &next()?)?),
            Some("--ir-dedup") => dedup = Some(1),
            Some("--preset") => preset = Some(PathBuf::from(next()?)),
            Some("--pack") => pack = Some(PathBuf::from(next()?)),
            Some("--import") => import = Some(PathBuf::from(next()?)),
            Some("--export-preset") => export = Some(PathBuf::from(next()?)),
            Some("--track") => settings.track = Some(next()?.into()),
            Some("--home") => settings.home = next()?.into(),
            Some("--echo") => echo = true,
            Some("--stereo") => stereo = true,
            Some("--rate") => {
                settings.explicit.rate = true;
                settings.rate = next()?
                    .to_string_lossy()
                    .parse()
                    .map_err(|_| lang.rate_range())?
            }
            Some("--buffer") => {
                settings.explicit.buffer = true;
                settings.size = next()?
                    .to_string_lossy()
                    .parse()
                    .map_err(|_| lang.buffer_range())?
            }
            Some("--gain") => {
                let db = next()?
                    .to_string_lossy()
                    .parse()
                    .map_err(|_| lang.gain_range(MASTER_LIMIT_DB))?;
                if !(-MASTER_LIMIT_DB..=MASTER_LIMIT_DB).contains(&db) {
                    return Err(lang.gain_range(MASTER_LIMIT_DB).into());
                }
                settings.explicit.gain = true;
                settings.gain_db = db;
            }
            Some("--render") => render = Some((PathBuf::from(next()?), PathBuf::from(next()?))),
            _ => return Err(lang.unknown_arg(arg.to_string_lossy()).into()),
        }
    }
    if help {
        print!("{}", terminal_text::help(lang));
        return Ok(());
    }
    if !matches!(settings.rate, 44100 | 48000 | 96000) {
        return Err(lang.rate_range().into());
    }
    settings
        .format()
        .validate()
        .map_err(|_| lang.buffer_range())?;
    if (!doctor && seconds.is_some())
        || (doctor
            && (render.is_some()
                || import.is_some()
                || export.is_some()
                || pack.is_some()
                || settings.track.is_some()
                || settings.midi.is_some()))
    {
        return Err("Use doctor [--seconds N] with a board source and optional --rate".into());
    }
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
            return Err(lang.import_alone().into());
        }
        println!(
            "{}",
            lang.imported(library::sharing::import(&dir, &settings.home)?.display())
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
        return Err(lang.preset_source().into());
    }
    settings.explicit.board = selected.is_some()
        || preset.is_some()
        || external
        || echo
        || engine.is_some()
        || length.is_some()
        || dedup.is_some();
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
                return Err(lang.no_effect(kind.name()).into());
            }
        }
    }
    if echo && !rifflumen::editor::Macro::Space.read(&board).1 {
        rifflumen::editor::Macro::Space.change(&mut board, None)?;
    }
    if doctor {
        return doctor::run(&board, settings.rate, seconds.unwrap_or(8));
    }
    if let Some(dir) = pack {
        println!(
            "{}",
            lang.packed(library::sharing::pack(&board, &dir)?.display())
        );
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
            "{}  |  {} Hz  |  {:.1} dBFS {}",
            output.display(),
            settings.rate,
            20. * peak.log10(),
            lang.peak()
        );
        if peak > 1. {
            eprintln!("{}", lang.peak_warning());
        }
        return Ok(());
    }
    tui::run(settings, board, lang)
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
