use rifflumen::{preset::Kind, Result};
use rifflumen_ampero::{convert, Asset, Options, Status};
use std::{env, path::PathBuf, process::ExitCode};

const USAGE: &str = "rifflumen-ampero convert <file.prst|directory> --out <new-directory> [--scene 1..5] [--nam A4=head.nam] [--ir A5=cab.wav]\nrifflumen-ampero factory <firmware.bin> (--out <library> | --install)";

fn run() -> Result<ExitCode> {
    let mut args = env::args().skip(1);
    match args.next().as_deref() {
        Some("factory") => {
            let input = PathBuf::from(args.next().ok_or(USAGE)?);
            let root = match args.next().as_deref() {
                Some("--out") => PathBuf::from(args.next().ok_or(USAGE)?),
                Some("--install") => rifflumen::library::home(),
                _ => return Err(USAGE.into()),
            };
            if args.next().is_some() {
                return Err(USAGE.into());
            }
            let n = rifflumen_ampero::factory::import(&input, &root)?;
            println!(
                "99 factory patches, {n} playable scenes in {}. See reports for approximations.",
                root.display()
            );
            return Ok(ExitCode::SUCCESS);
        }
        Some("--help" | "-h") => {
            println!("{USAGE}");
            return Ok(ExitCode::SUCCESS);
        }
        Some("convert") => (),
        _ => return Err(USAGE.into()),
    }
    let input = PathBuf::from(args.next().ok_or(USAGE)?);
    let mut out = None;
    let mut options = Options::default();
    while let Some(flag) = args.next() {
        let value = args.next().ok_or(USAGE)?;
        match flag.as_str() {
            "--out" if out.is_none() => out = Some(PathBuf::from(value)),
            "--scene" => {
                options.scene = value.parse()?;
                if !(1..=5).contains(&options.scene) {
                    return Err("Scene number must be 1 through 5".into());
                }
            }
            "--nam" | "--ir" => {
                let (slot, path) = value.split_once('=').ok_or(USAGE)?;
                options.assets.push(Asset {
                    slot: slot.to_ascii_uppercase(),
                    path: path.into(),
                    kind: if flag == "--nam" { Kind::Nam } else { Kind::Ir },
                });
            }
            _ => return Err(USAGE.into()),
        }
    }
    let mut success = 0;
    let mut partial = 0;
    let mut failure = 0;
    for report in convert(&input, &out.ok_or(USAGE)?, &options)? {
        match report.status {
            Status::Success => success += 1,
            Status::Partial => partial += 1,
            Status::Failure => failure += 1,
        }
        println!("{:?}  {}", report.status, report.source.display());
        if let Some(path) = report.output {
            println!("  → {}", path.display());
        }
        for warning in report.warnings {
            println!("  {}  {}", warning.slot, warning.message);
        }
        if let Some(e) = report.error {
            eprintln!("  {}: {e}", report.source.display());
        }
    }
    println!("{success} succeeded, {partial} partial, {failure} failed");
    Ok(if failure == 0 {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    })
}

fn main() -> ExitCode {
    run().unwrap_or_else(|e| {
        eprintln!("{e}");
        ExitCode::FAILURE
    })
}
