//! In-memory by default. Only --archive writes a reference pair. Never plays audio.
use rifflumen::{
    audio::{
        self,
        reference::{capture, Channels, Progress, Take},
    },
    dsp::locks::Locks,
    library, preset, tone_match, wav, Format, Frame, Result,
};
use std::{env, path::Path, sync::atomic::AtomicBool};

const HELP: &str = "reference --inputs
reference <strike|preset.json> --device <exact input name> <DI> <L> <R>
reference <strike|preset.json> --files <DI.wav> <reference.wav>
Channel numbers start at 1. Device mode captures 15 s in memory after the first pluck.
Append --candidate NEW.json to save an improved preset. Use --archive NEW_DIR instead to store a private DI/reference pair from the device.";

fn peak(samples: &[Frame]) -> f32 {
    let max = samples
        .as_flattened()
        .iter()
        .map(|x| x.abs())
        .fold(0., f32::max);
    20. * max.max(1e-9).log10()
}

fn main() -> Result<()> {
    let mut args = env::args().skip(1).collect::<Vec<_>>();
    if args.is_empty() || args == ["--help"] {
        println!("{HELP}");
        return Ok(());
    }
    if args == ["--inputs"] {
        for input in audio::devices()?.0 {
            println!(
                "{} | {} ch | {} Hz",
                input.name, input.channels, input.discovered_rate
            );
        }
        return Ok(());
    }
    let archive = if args.len() == 8 && args[1] == "--device" && args[6] == "--archive" {
        let dir = std::path::PathBuf::from(args.pop().unwrap());
        args.pop();
        if dir.exists() {
            return Err("Archive already exists".into());
        }
        Some(dir)
    } else {
        None
    };
    let save = if args.len() >= 3 && args[args.len() - 2] == "--candidate" {
        let file = args.pop().unwrap();
        args.pop();
        if Path::new(&file).exists() || !file.ends_with(".json") {
            return Err("Choose a new .json file".into());
        }
        Some(file)
    } else {
        None
    };
    let board = match args[0].as_str() {
        "strike" => preset::factory(4),
        path => library::load(Path::new(path))?,
    };
    let (rate, take) = match &args[1..] {
        [mode, name, dry, left, right] if mode == "--device" => {
            let mut devices = audio::devices()?.0.into_iter().filter(|e| e.name == *name);
            let device = devices.next().ok_or("Input device not found")?;
            if devices.next().is_some() {
                return Err("Ambiguous device name".into());
            }
            let ch = |s: &str| {
                s.parse::<usize>()
                    .ok()
                    .and_then(|n| n.checked_sub(1))
                    .ok_or("Invalid channel")
            };
            let channels = Channels {
                dry: ch(dry)?,
                left: ch(left)?,
                right: ch(right)?,
            };
            let rate = device.discovered_rate;
            let take = capture(
                &device,
                rate,
                channels,
                &AtomicBool::new(false),
                |phase| match phase {
                    Progress::Waiting => {
                        eprintln!("Ready    {rate} Hz    DI {dry}    L {left}    R {right}")
                    }
                    Progress::Recording(seconds) => eprintln!("Recording | {seconds} s left"),
                    Progress::Analyzing => eprintln!("Input closed | analyzing"),
                },
            )?;
            (rate, take)
        }
        [mode, di, wet] if mode == "--files" => {
            let (rate, dry) = wav::read_clip(Path::new(di), 2000, 30000)?;
            let (other, reference) = wav::read_clip(Path::new(wet), 2000, 30000)?;
            if other != rate {
                return Err("Different sample rates".into());
            }
            (rate, Take { dry, reference })
        }
        _ => return Err(HELP.into()),
    };
    let format = Format { rate, size: 128 };
    let peaks = [peak(&take.dry), peak(&take.reference)];
    eprintln!(
        "DI peak {:.1} dBFS | reference peak {:.1} dBFS",
        peaks[0], peaks[1]
    );
    if let Some(dir) = archive {
        use rifflumen_lab::archive::{self, Origin};
        archive::save(&dir, Origin::Device, rate, &take.dry, &take.reference)?;
        eprintln!(
            "Saved synchronized pair | {rate} Hz | {} frames",
            take.dry.len()
        );
        return Ok(());
    }
    let m =
        tone_match::match_reference(&board, format, Locks::default(), &take.dry, &take.reference)?;
    let mut data = m.measurements(rate);
    data["di_and_reference_peaks_dbfs"] = peaks.into();
    data["frames"] = take.dry.len().into();
    println!("{}", serde_json::to_string_pretty(&data)?);
    if let Some(path) = save.filter(|_| m.candidate != board) {
        library::save(&m.candidate, Path::new(&path), false)?;
    }
    Ok(())
}
