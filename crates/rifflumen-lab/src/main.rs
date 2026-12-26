mod analysis;
mod assets;
mod bench;
mod calibrate;
mod compare;
mod excite;
mod quality;
mod report;
mod suite;
mod train;
mod verify;

use rifflumen::{practice::loudness, Frame, Result};
use rifflumen_lab::signals;
use std::{fs, path::Path};

const HELP: &str = "RiffLumen Lab / DSP and capture tools
  quality NEW_DIR [--baseline baseline.json | --capture]
  import DI.wav REFERENCE.wav NEW_PAIR_DIR
  verify BANK.json NEW_DIR [--baseline report.json] [--listen]
    BANK is an array of {id, pair, original, candidate, offset_frames?} relative to BANK.json.
    Choose preset.json, model.nam, strike, strike-amp, strike-drive or strike-picks.
    Without --listen, saves measurements only. A baseline enables strict regression checks.
  modules-demo NEW_DIR
    Create a synthetic serial rig, isolated fit/check pairs and a starter plan.json.
  modules PLAN.json NEW_DIR [--python /absolute/venv/bin/python | --reuse PREVIOUS_DIR] [--epochs N] [--playable-strike] [--listen]
    Plan paths are relative to the plan. Use one-based lane A slots and separate mono pairs.
    Disable every other effect on isolated captures. Keep the complete stereo chain for chain_check.
    Optional picking_check uses a separate soft/hard performance with the same measured offset.
    With serial_fit and serial_check, refine the amp through the frozen drive and cabinet.
    Match the amp fit duration. Use an independent serial check. Only fit probes go to Python.
    Optional reamp {input_db, level_db} sets total gain into the drive and preset output in dB.
    Set delay_frames to 0 for already aligned reamp takes. Cabinet-only plans need no Python.
    --reuse rechecks previously accepted drive/amp models on the same fitting data without training.
    The reviewed preset is saved only after independent stage and full-chain checks pass.
  demo NEW_DIR
  capture preflight EXACT_INTERFACE SEND RETURN
  capture diagnose EXACT_INTERFACE SEND RETURN --arm-isolated-send
    Sends one 3 s bypass probe including silence. Prints measurements without writing any files.
  capture session NEW_DIR EXACT_INTERFACE SEND RETURN --arm-isolated-send
    Keeps a single stream open, silent between commands. Confirm each patch in a terminal.
    Use bypass, drive, amp, cab, chain (the three together), verify (bypass again), then quit.
  capture take NEW_DIR bypass EXACT_INTERFACE SEND RETURN --arm-isolated-send
  capture take DIR drive|amp|cab EXACT_INTERFACE SEND RETURN --arm-isolated-send
    STRIKE scene 1. Preflight only inspects device settings. Each armed take sends bounded
    probes and measures one mono return. Requires --features reference and a dedicated 48 kHz
    path (one-based, SEND >= 3). Disconnect speakers and headphones, disable monitoring.
    Use a temporary patch. Bypass all effects first, then enable ONLY the requested stage.
    Keep routing and levels fixed. Bypass stores measurements only. Stages save local WAV pairs.
  capture status DIR
  capture plan DIR CHAIN_PAIR [PICKING_PAIR] [--cab-only]
    Offline. Use separate full-chain performances. Pass the resulting plan.json or cab-plan.json
    to modules. No training, preset changes or playback during plan creation.
  reamp EXACT_INTERFACE SEND RETURN NEW_DIR --arm-isolated-send [--transport-frames N] [--dynamic-probe]
    Requires the reference feature. Plays a test signal. Use only a dedicated 48 kHz reamp send
    with monitoring off. Channels start at 1. Records the selected mono return locally.
    For isolated drives and amps, --dynamic-probe adds stepped sweeps at the same peak limit.
    For cabinets, supply measured bypass latency to retain the direct arrival before the peak.
  train FIT_PAIR CHECK_PAIR ORIGINAL NEW_DIR --python /absolute/venv/bin/python [--epochs N] [--delay FRAMES] [--listen]
    Local mono training uses the left return. Install neural-amp-modeler==0.13.0 in the isolated environment.
    Use a different take for CHECK_PAIR. The model remains experimental until reviewed.
  probe NEW_DIR
  assets LIBRARY NEW_DIR
  blend A.wav B.wav OUTPUT.wav MIX_PERCENT OFFSET_FRAMES [--invert]
  calibrate DRY.wav REFERENCE.wav PRESET.json NEW_DIR
  bench builtin|ampero|PRESET_DIR NEW_DIR [--rate HZ] [--block FRAMES] [--baseline report.json]
  suite builtin|ampero|PRESET_DIR NEW_DIR [--rate HZ] [--block FRAMES] [--baseline baseline.json] [--audio]
  compare REFERENCE.wav CANDIDATE.wav NEW_DIR [--offset FRAMES] [--tone HZ]

Offset is positive when the candidate starts late. Use --tone only with a steady sine.
Choose a new output directory. Only explicitly armed reamp, capture diagnose, session and take open audio streams.";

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
        [cmd, opts @ ..] if cmd == "capture" => excite::session::run(opts)?,
        #[cfg(feature = "reference")]
        [cmd, opts @ ..] if cmd == "reamp" => excite::device(opts)?,
        #[cfg(not(feature = "reference"))]
        [cmd, ..] if cmd == "reamp" => {
            return Err("Build rifflumen-lab with --features reference to enable device I/O".into())
        }
        [cmd, out] if cmd == "modules-demo" => train::modules::demo(out.as_ref())?,
        [cmd, opts @ ..] if cmd == "modules" => train::modules::run(opts)?,
        [cmd, out] if cmd == "demo" => excite::demo(out.as_ref())?,
        [cmd, options @ ..] if cmd == "train" => train::run(options)?,
        [] => println!("{HELP}"),
        [cmd] if matches!(cmd.as_str(), "-h" | "--help") => println!("{HELP}"),
        [cmd, out, opts @ ..] if cmd == "quality" => quality::run(out.as_ref(), opts)?,
        [cmd, bank, out, opts @ ..] if cmd == "verify" => {
            verify::run(bank.as_ref(), out.as_ref(), opts)?
        }
        [cmd, di, wet, out] if cmd == "import" => {
            use rifflumen_lab::archive::{self, Origin};
            let (rate, dry, target) = archive::read_files(di.as_ref(), wet.as_ref())?;
            archive::save(out.as_ref(), Origin::Imported, rate, &dry, &target)?;
        }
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
