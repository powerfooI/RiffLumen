mod analysis;
mod assets;
mod bench;
mod calibrate;
mod compare;
mod report;
mod suite;

use rifflumen::{practice::loudness, Frame, Result};
use rifflumen_lab::signals;
use std::{fs, path::Path};

const HELP: &str = "RiffLumen Lab • offline audio tools
  probe NEW_DIR
  assets LIBRARY NEW_DIR
  blend A.wav B.wav OUTPUT.wav MIX_PERCENT OFFSET_FRAMES [--invert]
  calibrate DRY.wav REFERENCE.wav PRESET.json NEW_DIR
  bench builtin|ampero|PRESET_DIR NEW_DIR [--rate HZ] [--block FRAMES] [--baseline report.json]
  suite builtin|ampero|PRESET_DIR NEW_DIR [--rate HZ] [--block FRAMES] [--baseline baseline.json] [--audio]
  compare REFERENCE.wav CANDIDATE.wav NEW_DIR [--offset FRAMES] [--tone HZ]

Offset is positive when the candidate starts late. Use --tone only with a steady sine.
Every command creates a new output directory. No device is opened.";

fn write_wave(path: &Path, samples: impl IntoIterator<Item = Frame>, rate: u32) -> Result<()> {
    let mut out = hound::WavWriter::new(
        std::io::BufWriter::new(fs::File::create_new(path)?),
        hound::WavSpec {
            channels: 2,
            sample_rate: rate,
            bits_per_sample: 16,
            sample_format: hound::SampleFormat::Int,
        },
    )?;
    for pair in samples {
        for value in pair {
            out.write_sample((value * 32767.).round() as i16)?;
        }
    }
    out.finalize()?;
    Ok(())
}

fn probe(out: &Path) -> Result<()> {
    fs::create_dir(out)?;
    let rate = 48000;
    let plucks = loudness::reference(rate).into_iter().map(|x| [x; 2]);
    write_wave(
        &out.join("plucks.wav"),
        plucks.chain(std::iter::repeat_n([0.; 2], rate as usize * 3)),
        rate,
    )?;
    let sine =
        (0..rate * 3).map(|i| [0.1 * (std::f32::consts::TAU * (i % 48) as f32 / 48.).sin(); 2]);
    write_wave(&out.join("sine-1k.wav"), sine, rate)
}

fn run(args: &[String]) -> Result<()> {
    match args {
        [] => println!("{HELP}"),
        [cmd] if matches!(cmd.as_str(), "-h" | "--help") => println!("{HELP}"),
        [cmd, bank, out, opts @ ..] if cmd == "bench" => bench::run(bank, Path::new(out), opts)?,
        [cmd, bank, out, opts @ ..] if cmd == "suite" => suite::run(bank, Path::new(out), opts)?,
        [cmd, dry, reference, preset, out] if cmd == "calibrate" => calibrate::run(
            dry.as_ref(),
            reference.as_ref(),
            preset.as_ref(),
            out.as_ref(),
        )?,
        [cmd, root, out] if cmd == "assets" => assets::catalog(root.as_ref(), out.as_ref())?,
        [cmd, a, b, out, mix, offset, options @ ..]
            if cmd == "blend" && (options.is_empty() || options == ["--invert"]) =>
        {
            assets::blend(
                a.as_ref(),
                b.as_ref(),
                out.as_ref(),
                mix.parse()?,
                offset.parse()?,
                !options.is_empty(),
            )?
        }
        [cmd, out] if cmd == "probe" => probe(Path::new(out))?,
        [cmd, a, b, out, opts @ ..] if cmd == "compare" => {
            compare::run(Path::new(a), Path::new(b), Path::new(out), opts)?
        }
        _ => return Err(HELP.into()),
    }
    Ok(())
}

fn main() {
    if let Err(e) = run(&std::env::args().skip(1).collect::<Vec<_>>()) {
        eprintln!("rifflumen-lab: {e}");
        std::process::exit(1)
    }
}
