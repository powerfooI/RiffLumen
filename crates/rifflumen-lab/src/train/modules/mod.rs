//! Train isolated stages and evaluate the assembled rig on an independent
//! full-chain capture. The training worker never receives a check signal.
mod cabinet;
mod coverage;
mod demo;
mod preflight;
mod residual;
pub(crate) use demo::demo;

use super::{
    archive, external_esr, inputs, parity, python, separate, verify, Format, Frame, Pair, Rack,
    Result, SerialFit,
};
use rifflumen::{
    library,
    preset::{Kind, Pedal, Preset},
};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
};

type Snapshot = BTreeMap<String, archive::Manifest>;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Plan {
    original: String,
    chain_check: PathBuf,
    serial_check: Option<PathBuf>,
    serial_fit: Option<PathBuf>,
    picking_check: Option<PathBuf>,
    offset_frames: Option<isize>,
    captures: Option<Snapshot>,
    reamp: Option<Reamp>,
    drive: Option<Source>,
    amp: Option<Source>,
    cab: Option<Source>,
}

// Absolute playback levels derived from the reamp path, never fitted to a
// validation take. Input is the combined preset and first NAM drive gain.
#[derive(Clone, Copy, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Reamp {
    input_db: i16,
    level_db: i16,
}

impl Reamp {
    fn drive_db(self, original: &Preset) -> Result<i16> {
        let mut levels = Preset::empty("Reamp levels");
        levels.input_db = self.input_db;
        levels.level_db = self.level_db;
        levels.validate()?;
        let delta = self.input_db - original.input_db;
        let drive = Kind::Nam.parameters()[0];
        if !(drive.min..=drive.max).contains(&delta) {
            return Err("Reamp correction exceeds the first NAM drive range".into());
        }
        Ok(delta)
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Source {
    slot: usize,
    fit: PathBuf,
    check: PathBuf,
    delay_frames: Option<isize>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Stage {
    Drive,
    Amp,
    Cab,
}

impl Stage {
    fn name(self) -> &'static str {
        match self {
            Self::Drive => "drive",
            Self::Amp => "amp",
            Self::Cab => "cab",
        }
    }

    fn supports(self, kind: Kind) -> bool {
        match self {
            Self::Drive => matches!(kind, Kind::GreenDrive | Kind::Overdrive | Kind::Distortion),
            Self::Amp => matches!(
                kind,
                Kind::Brit2204 | Kind::Crunch | Kind::Stack | Kind::Strike
            ),
            Self::Cab => matches!(kind, Kind::V30 | Kind::Speaker | Kind::Ir),
        }
    }
}

impl Plan {
    fn stages(&self, original: &Preset) -> Result<Vec<(Stage, &Source)>> {
        if !original.lanes[1].is_empty() || !original.routing.inactive() {
            return Err("Use a serial lane A preset with an optional POST chain".into());
        }
        let mut items = Vec::new();
        let mut previous = 0;
        for (stage, source) in [
            (Stage::Drive, &self.drive),
            (Stage::Amp, &self.amp),
            (Stage::Cab, &self.cab),
        ] {
            let Some(source) = source else { continue };
            if source.slot <= previous || source.slot > original.lanes[0].len() {
                return Err("Expected increasing one-based drive, amp and cabinet slots".into());
            }
            let pedal = &original.lanes[0][source.slot - 1];
            if !stage.supports(pedal.kind) || !pedal.enabled {
                return Err(
                    format!("Expected an enabled {} at A{}", stage.name(), source.slot).into(),
                );
            }
            if pedal.scenes.iter().any(Option::is_some)
                || pedal
                    .midi
                    .iter()
                    .chain(&pedal.extra_midi)
                    .any(Option::is_some)
            {
                return Err(
                    "Export a static copy without scenes or MIDI on the replaced slots".into(),
                );
            }
            previous = source.slot;
            items.push((stage, source));
        }
        if items.is_empty() {
            return Err("Provide at least one isolated stage".into());
        }
        if let Some(reamp) = self.reamp {
            if self.serial_check.is_none()
                || items.len() != 3
                || items[2].1.slot != items[0].1.slot + 2
            {
                return Err(
                    "Reamp levels require consecutive drive, amp and cab slots and a serial check"
                        .into(),
                );
            }
            reamp.drive_db(original)?;
        }
        Ok(items)
    }
}

struct Options<'a> {
    interpreter: Option<&'a Path>,
    reuse: Option<&'a Path>,
    epochs: usize,
    listen: bool,
    playable_strike: bool,
}

fn options(args: &[String]) -> Result<Options<'_>> {
    let mut args = args.iter();
    let mut options = Options {
        interpreter: None,
        reuse: None,
        epochs: 48,
        listen: false,
        playable_strike: false,
    };
    while let Some(key) = args.next() {
        match key.as_str() {
            "--python" => options.interpreter = Some(Path::new(args.next().ok_or(crate::HELP)?)),
            "--reuse" => options.reuse = Some(Path::new(args.next().ok_or(crate::HELP)?)),
            "--epochs" => options.epochs = args.next().ok_or(crate::HELP)?.parse()?,
            "--listen" => options.listen = true,
            "--playable-strike" => options.playable_strike = true,
            _ => return Err(crate::HELP.into()),
        }
    }
    if options.reuse.is_some() && options.interpreter.is_some() {
        return Err("Choose either --reuse or --python".into());
    }
    if !(1..=500).contains(&options.epochs)
        || options
            .interpreter
            .is_some_and(|p| !p.is_absolute() || !p.is_file())
    {
        return Err("Use an absolute Python path and 1–500 epochs".into());
    }
    Ok(options)
}

fn isolated(pair: &Pair, chain: &Pair) -> Result<()> {
    separate(pair, chain)?;
    if (pair.meta.origin == archive::Origin::Synthetic)
        != (chain.meta.origin == archive::Origin::Synthetic)
    {
        return Err("Cannot mix synthetic fixtures with real captures".into());
    }
    // A mono FFT can return slightly different rounding in its real and
    // imaginary lanes. Only tolerate residuals 100 dB below the return.
    let mut power = 0.;
    let mut difference = 0.;
    for &[l, r] in &pair.target {
        power += f64::from(l).powi(2);
        difference += f64::from(l - r).powi(2);
    }
    if pair.dry.iter().any(|x| x[0] != x[1]) || difference > power * 1e-10 {
        return Err(
            "Isolated stages require a mono send and mono return. Disable stereo and time effects"
                .into(),
        );
    }
    Ok(())
}

// Rechecking an assembly with fresh takes must not require retraining.
// Copy local artifacts into the new review, never modify the original run.
fn reuse(dir: &Path, output: &Path, expected: &serde_json::Value) -> Result<()> {
    let previous: serde_json::Value =
        serde_json::from_reader(fs::File::open(dir.join("result.json"))?)?;
    if previous["accepted"] != true
        || [
            "stage",
            "rate",
            "delay_frames",
            "fit_sha256",
            "serial_training",
        ]
        .iter()
        .any(|&k| previous[k] != expected[k])
    {
        return Err("Previous model was rejected or used a different fit capture or timing".into());
    }
    for name in ["model.nam", "training.json", "parity.bin"] {
        fs::copy(dir.join(name), output.join(name))?;
    }
    Ok(())
}

// Isolated and serial probes have no gate, preset trims or stereo POST.
// Keep a unity-gain copy before applying the playback-only correction.
struct Assembly {
    candidate: Preset,
    stack: Preset,
    drive_db: i16,
}

impl Assembly {
    fn new(original: &Preset, reamp: Option<Reamp>) -> Result<Self> {
        let mut candidate = original.clone();
        candidate.name = "Modular capture".to_owned();
        let mut drive_db = 0;
        if let Some(reamp) = reamp {
            candidate.level_db = reamp.level_db;
            drive_db = reamp.drive_db(original)?;
        }
        Ok(Self {
            candidate,
            stack: Preset::empty("Serial check"),
            drive_db,
        })
    }

    // Keep the training and coverage checks in the original, flat asset
    // format. Run both independent checks through the player-facing pedals.
    fn playable_strike(&mut self, original: &Preset, slots: [usize; 3]) -> Result<()> {
        for (index, slot) in slots.into_iter().enumerate() {
            let role = original.lanes[0][slot - 1].kind;
            for pedal in [
                &mut self.candidate.lanes[0][slot - 1],
                &mut self.stack.lanes[0][index],
            ] {
                let path = pedal.file.take().ok_or("Missing isolated model")?;
                *pedal = Pedal::captured(role, path, pedal.values[0]);
            }
        }
        self.candidate.name = "STRIKE Studio".into();
        self.stack.validate()?;
        self.candidate.validate()
    }

    fn trim(&self, stage: Stage) -> i16 {
        if stage == Stage::Drive {
            self.drive_db
        } else {
            0
        }
    }

    fn install(&mut self, stage: Stage, slot: usize, mut pedal: Pedal) {
        self.stack.lanes[0].push(pedal.clone());
        // Preserve the trigger level of the original gate upstream of the NAM.
        if stage == Stage::Drive {
            pedal.values[0] = self.trim(stage);
        }
        self.candidate.lanes[0][slot - 1] = pedal;
    }
}

// The isolated amplifier doesn't see the peaks produced by a drive pedal.
// Freeze the drive and the cabinet, and provide a second supervised path
// for the amp. Never include the playback trims, gate or check recordings.
fn serial_training(
    captures: &preflight::Captures<'_>,
    stack: &Preset,
    result: &mut serde_json::Value,
) -> Result<Option<SerialFit>> {
    let Some(serial) = &captures.serial_fit else {
        return Ok(None);
    };
    let rate = serial.meta.rate;
    let [drive, _, cab] = captures.jobs.as_slice() else {
        return Err("Serial fitting requires a complete stack".into());
    };
    let pair = serial.load()?;
    let (_, mut driven) = inputs(&pair, Some(0))?;
    for (pair, frame) in driven
        .iter_mut()
        .zip(super::render(stack, rate, &pair.dry)?)
    {
        pair[0] = frame[0];
    }
    let (_, cabinet_fit) = inputs(&cab.fit.load()?, Some(0))?;
    let ir = cabinet::identify(&cabinet_fit, rate)?;
    result["serial_training"] = json!({
        "drive_fit_sha256":drive.fit.meta.sha256,
        "cab_fit_sha256":cab.fit.meta.sha256,
        "serial_fit_sha256":serial.meta.sha256,
    });
    Ok(Some(SerialFit { driven, ir }))
}

fn model(
    job: &preflight::Job<'_>,
    dir: &Path,
    options: &Options<'_>,
    assembly: &Assembly,
    captures: &preflight::Captures<'_>,
) -> Result<Pedal> {
    let stage = job.stage;
    let source = job.source;
    let rate = job.fit.meta.rate;
    // The cabinet peak includes acoustic delay. Use only known transport
    // latency, or zero for captures which are already synchronized.
    let delay = source.delay_frames.or((stage == Stage::Cab).then_some(0));
    let (lag, data) = inputs(&job.fit.load()?, delay)?;
    archive::create_dir(dir)?;
    let mut result = json!({"stage":stage.name(),"slot":source.slot,"rate":rate,
        "fit_sha256":job.fit.meta.sha256,"check_sha256":job.check.meta.sha256,"delay_frames":lag});
    let serial = if stage == Stage::Amp {
        serial_training(captures, &assembly.stack, &mut result)?
    } else {
        None
    };
    result["input_coverage"] = coverage::inspect(
        &assembly.candidate,
        source.slot,
        &captures.chain.load()?,
        &data,
        assembly.trim(stage),
        serial.as_ref().map(|s| s.driven.as_slice()),
    )?;
    let (pedal, limit) = if stage == Stage::Cab {
        let ir = cabinet::identify(&data, rate)?;
        drop(data);
        let path = dir.join("cabinet.wav");
        archive::write_ir(&path, rate, &ir)?;
        result["taps"] = ir.len().into();
        (Pedal::asset(Kind::Ir, path), 0.01)
    } else {
        if let Some(root) = options.reuse {
            drop(data);
            reuse(&root.join(stage.name()), dir, &result)?;
        } else {
            python(
                options.interpreter.ok_or("Missing --python")?,
                dir,
                rate,
                options.epochs,
                data,
                serial,
            )?;
        }
        result["reused"] = options.reuse.is_some().into();
        result["max_export_error"] = parity(dir, rate)?.into();
        (Pedal::asset(Kind::Nam, dir.join("model.nam")), 0.05)
    };
    let mut single = Preset::empty(stage.name());
    single.lanes[0].push(pedal.clone());
    let esr = external_esr(&job.check.load()?, &single, lag)?;
    result["independent_esr"] = esr.into();
    result["limit"] = limit.into();
    result["accepted"] = (esr <= limit).into();
    serde_json::to_writer_pretty(fs::File::create_new(dir.join("result.json"))?, &result)?;
    println!(
        "{} | independent ESR {esr:.6} | limit {limit}",
        stage.name()
    );
    if esr > limit {
        return Err(format!(
            "{} failed isolated validation. No preset saved",
            stage.name()
        )
        .into());
    }
    Ok(pedal)
}

fn parse_plan(base: &Path, data: &[u8]) -> Result<(Plan, Preset)> {
    let plan: Plan = serde_json::from_slice(data)?;
    let original = verify::board(base, &plan.original)?;
    Ok((plan, original))
}

pub(crate) fn validate_plan(base: &Path, data: &[u8]) -> Result<Snapshot> {
    let (plan, original) = parse_plan(base, data)?;
    Ok(preflight::scan(base, &plan, plan.stages(&original)?)?.snapshot())
}

pub(crate) fn run(args: &[String]) -> Result<()> {
    let [file, out, extras @ ..] = args else {
        return Err(crate::HELP.into());
    };
    let options = options(extras)?;
    let file = Path::new(file).canonicalize()?;
    let base = file.parent().ok_or("Missing plan directory")?;
    let (plan, original) = parse_plan(base, &fs::read(&file)?)?;
    let items = plan.stages(&original)?;
    if items.iter().any(|(s, _)| *s != Stage::Cab)
        && options.interpreter.is_none()
        && options.reuse.is_none()
    {
        return Err("Drive and amp fitting require --python /absolute/venv/bin/python or --reuse PREVIOUS_DIR".into());
    }
    let playable = if options.playable_strike {
        let [(_, drive), (_, amp), (_, cab)] = items.as_slice() else {
            return Err("Playable STRIKE requires all three isolated stages".into());
        };
        let slots = [drive.slot, amp.slot, cab.slot];
        if plan.original != "strike"
            || plan.reamp.is_none()
            || plan.picking_check.is_none()
            || slots.map(|i| original.lanes[0][i - 1].kind)
                != [Kind::GreenDrive, Kind::Brit2204, Kind::V30]
        {
            return Err(
                "Use a STRIKE plan with reamp levels and an independent picking check".into(),
            );
        }
        Some(slots)
    } else {
        None
    };
    let captures = preflight::scan(base, &plan, items)?;
    let mut assembly = Assembly::new(&original, plan.reamp)?;
    archive::create_dir(Path::new(out))?;
    let out = Path::new(out).canonicalize()?;
    for job in &captures.jobs {
        let pedal = model(
            job,
            &out.join(job.stage.name()),
            &options,
            &assembly,
            &captures,
        )?;
        assembly.install(job.stage, job.source.slot, pedal);
    }
    let correction = if let Some(fit) = &captures.serial_fit {
        residual::apply(&mut assembly, &fit.load()?)?
    } else {
        None
    };
    if let Some(slots) = playable {
        assembly.playable_strike(&original, slots)?;
    }
    let Assembly {
        candidate, stack, ..
    } = assembly;
    let serial_esr = if let Some(check) = captures.serial {
        let esr = external_esr(&check.load()?, &stack, 0)?;
        println!("Serial Drive → Amp → Cab    independent ESR {esr:.6}");
        Some(esr)
    } else {
        None
    };
    let review = |id: &str, pair, offset_frames, folder: &str| {
        verify::review(
            verify::Trial {
                id: id.to_owned(),
                pair,
                original: original.clone(),
                candidate: candidate.clone(),
                offset_frames,
            },
            &out.join(folder),
            options.listen,
        )
    };
    let main = review(
        "Complete chain",
        captures.chain.load()?,
        plan.offset_frames,
        "review",
    )?;
    let anchor = main.fixed.offset_frames;
    let mut flags = review_flags(main, false);
    if serial_esr.is_some_and(|esr| esr > 0.05) {
        flags.push("Serial ESR exceeds 0.05".into());
    }
    if let Some(pair) = captures.picks {
        // Freeze timing before the single-note check. Periodic notes can
        // otherwise move the apparent delay by a whole pitch cycle.
        let pick = review("Pick dynamics", pair.load()?, Some(anchor), "picking")?;
        flags.extend(
            review_flags(pick, true)
                .into_iter()
                .map(|f| format!("Picking    {f}")),
        );
    }
    serde_json::to_writer_pretty(
        fs::File::create_new(out.join("result.json"))?,
        &json!({
            "accepted":flags.is_empty(),"flags":flags,"review":"review/report.json","serial_esr": serial_esr,
            "reamp":plan.reamp,"residual_eq":correction, "playable_strike":options.playable_strike,
            "offset_frames":anchor, "picking":plan.picking_check.as_ref().map(|_| "picking/report.json"),
        }),
    )?;
    if !flags.is_empty() {
        return Err(format!(
            "Full-chain validation failed ({}). No preset saved",
            flags.join(", ")
        )
        .into());
    }
    library::save(&candidate, &out.join("preset.json"), false)?;
    println!(
        "Validated experimental preset | {}",
        out.join("preset.json").display()
    );
    Ok(())
}

// Relative comparisons alone could accept two equally poor renders.
// The limits are local Lab criteria, not a claim of perceptual equivalence.
fn review_flags(row: verify::Row, require_picks: bool) -> Vec<String> {
    let mut flags = row.changes;
    let after = &row.fixed.candidate;
    for (label, value, limit) in [
        ("Spectrum", after.spectrum_db, 3.),
        ("Envelope", after.envelope_db, 2.5),
        ("Loudness", after.loudness_lu, 1.5),
    ] {
        if value.abs() > limit {
            flags.push(format!("{label} exceeds {limit}"));
        }
    }
    if require_picks && after.attack_db.is_none() {
        flags.push("Insufficient distinct soft and hard attacks".to_owned());
    }
    flags
}

#[cfg(test)]
mod tests;
