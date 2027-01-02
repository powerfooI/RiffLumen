//! A guided, resumable STRIKE session. The hardware command always requires
//! a fresh, explicit route. Saved settings are only used to reject mismatches.
use super::{archive, fs, Measurement, Origin, Path, Result, RATE};
use serde::{Deserialize, Serialize};
use serde_json::json;
use sha2::{Digest, Sha256};

mod levels;
#[cfg(any(feature = "reference", test))]
mod live;
#[cfg(any(feature = "reference", test))]
mod timing;
use levels::Bypass;

#[cfg(any(feature = "reference", test))]
mod take;
#[cfg(test)]
mod tests;

const STAGES: [&str; 3] = ["drive", "amp", "cab"];

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Route {
    interface: String,
    device_fingerprint: String,
    send: usize,
    receive: usize,
    inputs: usize,
    outputs: usize,
}

#[derive(Serialize, Deserialize)]
struct Calibration {
    route: Route,
    rate: usize,
    delay: usize,
    gain: f32,
    fractional_frames: f32,
    tests: [BypassTest; 2],
}

#[derive(Serialize, Deserialize)]
struct BypassTest {
    raw: Measurement,
    aligned: Measurement,
}

impl BypassTest {
    fn validate(&self) -> Result<()> {
        Bypass::assess(&self.raw).require_clean()?;
        Bypass::assess(&self.aligned).require_clean()?;
        if self.raw.latency_frames != self.aligned.latency_frames
            || self.raw.removed_frames != self.raw.latency_frames
            || self.raw.correlation.signum() != self.aligned.correlation.signum()
            || self.raw.correlation.signum() != self.raw.coherent_gain.signum()
        {
            return Err("Inconsistent bypass timing or polarity".into());
        }
        Ok(())
    }
}

#[derive(Serialize, Deserialize)]
struct Record {
    stage: String,
    calibration_sha256: String,
    fit_sha256: String,
    check_sha256: String,
    send_gain: f32,
    pilot: Measurement,
    fit: Measurement,
    check: Measurement,
}

fn calibration(root: &Path) -> Result<(Calibration, String)> {
    read_calibration(&root.join("bypass.json"))
}

fn read_calibration(path: &Path) -> Result<(Calibration, String)> {
    let data = fs::read(path)?;
    let cal: Calibration = serde_json::from_slice(&data)?;
    for m in &cal.tests {
        m.validate()?;
    }
    let [a, b] = cal.tests.each_ref().map(|m| m.aligned.coherent_gain);
    if cal.rate != RATE
        || cal.delay > RATE / 4
        || cal.fractional_frames.abs() > 0.5
        || (a / b - 1.).abs() > 0.01
        || (cal.gain - (a + b) * 0.5).abs() > 1e-6
        || cal.tests.iter().any(|test| {
            let m = &test.aligned;
            m.latency_frames != cal.delay
                || m.removed_frames != cal.delay
                || m.correlation.signum() != cal.gain.signum()
        })
    {
        return Err("Invalid bypass calibration. Start a fresh session".into());
    }
    Ok((cal, format!("{:x}", Sha256::digest(data))))
}

fn check_clock(original: &Calibration, check: &Calibration) -> Result<()> {
    if original.route != check.route
        || original.delay != check.delay
        || (original.fractional_frames - check.fractional_frames).abs() > 0.01
        || (original.gain / check.gain - 1.).abs() > 0.01
    {
        return Err("Bypass changed during capture. Discard this session".into());
    }
    Ok(())
}

fn is_live(root: &Path) -> Result<bool> {
    Ok(root.join("single-stream").try_exists()?)
}

fn check_closing(root: &Path, original: &Calibration) -> Result<()> {
    if is_live(root)? {
        let path = root.join("closing-bypass.json");
        if !path.is_file() {
            return Err("Missing closing bypass. Run verify on the original stream before ending the session".into());
        }
        check_clock(original, &read_calibration(&path)?.0)?;
    }
    Ok(())
}

fn verify_stage(root: &Path, stage: &str, fingerprint: &str) -> Result<Record> {
    let dir = root.join(stage);
    let record: Record = serde_json::from_slice(&fs::read(dir.join("capture.json"))?)?;
    if record.stage != stage || record.calibration_sha256 != fingerprint {
        return Err(format!("Wrong stage or bypass calibration for {stage}").into());
    }
    for (role, expected) in [("fit", &record.fit_sha256), ("check", &record.check_sha256)] {
        let meta = archive::load(&dir.join(role))?.meta;
        if &meta.sha256 != expected || meta.rate != RATE as u32 || meta.origin != Origin::Device {
            return Err(format!("Changed or invalid {stage}/{role} capture").into());
        }
    }
    Ok(record)
}

fn status(root: &Path) -> Result<()> {
    let (cal, fingerprint) = calibration(root)?;
    println!(
        "{} | {} Hz | send {} | return {} | bypass {} {:+.3} frames | signed gain {:.4}",
        cal.route.interface,
        cal.rate,
        cal.route.send,
        cal.route.receive,
        cal.delay,
        cal.fractional_frames,
        cal.gain
    );
    if is_live(root)? {
        if root.join("closing-bypass.json").try_exists()? {
            check_closing(root, &cal)?;
            println!("Closing bypass verified");
        } else {
            println!("Pending closing bypass");
        }
    }
    for (stage, label) in STAGES
        .into_iter()
        .zip(["Green Drive", "Brit 2204", "V30 4x12"])
    {
        if root.join(stage).try_exists()? {
            let r = verify_stage(root, stage, &fingerprint)?;
            println!(
                "{stage}    verified    fit SNR {:.1} dB    check SNR {:.1} dB",
                r.fit.snr_db, r.check.snr_db
            );
        } else {
            println!("{stage} | pending | enable only {label}, bypass gate, volume and all other effects");
        }
    }
    if root.join("chain").try_exists()? {
        let r = verify_stage(root, "chain", &fingerprint)?;
        println!(
            "chain    verified    fit SNR {:.1} dB    check SNR {:.1} dB",
            r.fit.snr_db, r.check.snr_db
        );
    }
    Ok(())
}

fn plan(root: &Path, chain: &Path, picks: Option<&Path>, cab_only: bool) -> Result<()> {
    let (cal, fingerprint) = calibration(root)?;
    check_closing(root, &cal)?;
    let mut plan = json!({
        "original": "strike",
        "chain_check": chain.canonicalize()?,
        "picking_check": picks.map(Path::canonicalize).transpose()?,
    });
    for (stage, slot) in STAGES.into_iter().zip(3..) {
        if cab_only && stage != "cab" {
            continue;
        }
        if !root.join(stage).try_exists()? {
            return Err(format!("Missing isolated {stage} capture").into());
        }
        verify_stage(root, stage, &fingerprint)?;
        plan[stage] = json!({"slot":slot, "fit":format!("{stage}/fit"),
            "check":format!("{stage}/check"), "delay_frames":0});
    }
    if !cab_only && root.join("chain").try_exists()? {
        verify_stage(root, "chain", &fingerprint)?;
        plan["serial_fit"] = "chain/fit".into();
        plan["serial_check"] = "chain/check".into();
    }
    let snapshot = crate::train::modules::validate_plan(root, &serde_json::to_vec(&plan)?)?;
    plan["captures"] = serde_json::to_value(snapshot)?;
    let data = serde_json::to_vec_pretty(&plan)?;
    let dest = root.join(if cab_only {
        "cab-plan.json"
    } else {
        "plan.json"
    });
    let mut file = tempfile::NamedTempFile::new_in(root)?;
    std::io::Write::write_all(&mut file, &data)?;
    file.persist_noclobber(&dest)?;
    println!("Validated STRIKE plan | {}", dest.display());
    Ok(())
}

pub(crate) fn run(args: &[String]) -> Result<()> {
    match args {
        [cmd, dir] if cmd == "status" => status(dir.as_ref()),
        [cmd, dir, chain, opts @ ..] if cmd == "plan" => {
            let cab_only = opts.last().is_some_and(|a| a == "--cab-only");
            let picks = match &opts[..opts.len() - usize::from(cab_only)] {
                [] => None,
                [file] if !file.starts_with("--") => Some(Path::new(file)),
                _ => return Err(crate::HELP.into()),
            };
            plan(dir.as_ref(), chain.as_ref(), picks, cab_only)
        }
        #[cfg(feature = "reference")]
        [cmd, name, send, receive] if cmd == "preflight" => {
            hardware(Action::Preflight, name, send, receive)
        }
        #[cfg(feature = "reference")]
        [cmd, name, send, receive, arm] if cmd == "diagnose" && arm == "--arm-isolated-send" => {
            hardware(Action::Diagnose, name, send, receive)
        }
        #[cfg(feature = "reference")]
        [cmd, dir, name, send, receive, arm]
            if cmd == "session" && arm == "--arm-isolated-send" =>
        {
            use std::io::IsTerminal;
            if !std::io::stdin().is_terminal() {
                return Err("Use a terminal to confirm each isolated stage".into());
            }
            hardware(Action::Session(dir.as_ref()), name, send, receive)
        }
        #[cfg(feature = "reference")]
        [cmd, dir, stage, name, send, receive, arm]
            if cmd == "take"
                && arm == "--arm-isolated-send"
                && (stage == "bypass" || STAGES.contains(&stage.as_str())) =>
        {
            hardware(Action::Take(dir.as_ref(), stage), name, send, receive)
        }
        #[cfg(not(feature = "reference"))]
        [cmd, ..] if matches!(cmd.as_str(), "preflight" | "take" | "diagnose" | "session") => {
            Err("Build rifflumen-lab with --features reference for device capture".into())
        }
        _ => Err(crate::HELP.into()),
    }
}

#[cfg(feature = "reference")]
enum Action<'a> {
    Preflight,
    Diagnose,
    Take(&'a Path, &'a str),
    Session(&'a Path),
}

#[cfg(feature = "reference")]
fn hardware(action: Action<'_>, name: &str, send: &str, receive: &str) -> Result<()> {
    use rifflumen::audio::reamp;
    use std::sync::atomic::AtomicBool;
    if send.parse::<usize>()? < 3 {
        return Err("Use a dedicated send outside the main output pair".into());
    }
    let (input, output, channels) = super::endpoints(name, send, receive)?;
    let route = Route {
        interface: name.to_string(),
        device_fingerprint: format!(
            "{:x}",
            Sha256::digest(input.hardware_id().ok_or("Missing device identity")?)
        ),
        send: channels.1 + 1,
        receive: channels.0 + 1,
        inputs: input.channels,
        outputs: output.channels,
    };
    println!(
        "{name}    {RATE} Hz    {} inputs    {} outputs    send {send}    return {receive}",
        route.inputs, route.outputs
    );
    let cancel = AtomicBool::new(false);
    let exchange = |data| reamp::exchange(&input, &output, channels, data, &cancel);
    match action {
        Action::Preflight => {
            println!("Device preflight only. Verify the patch input, bypass, speaker isolation and monitoring manually.");
            Ok(())
        }
        Action::Diagnose => {
            let dry = timing::probe(91309, 2, 0, false);
            let (test, offset) = take::bypass(&dry, &exchange(super::padded(&dry))?, None)?;
            let mut report = serde_json::to_value(&test.raw)?;
            report["bypass"] = serde_json::to_value(Bypass::assess(&test.raw))?;
            report["probe_cutoff_hz"] = json!(timing::CUTOFF);
            report["fractional_frames"] = json!(offset);
            report["aligned"] = serde_json::to_value(&test.aligned)?;
            println!("{}", serde_json::to_string_pretty(&report)?);
            test.validate()
        }
        Action::Session(root) => {
            if root.is_symlink() || root.try_exists()? {
                return Err("Choose a new session directory".into());
            }
            let mut session = reamp::Session::open(&input, &output, channels)?;
            live::run(root, route, std::io::stdin().lock(), |data| {
                session.exchange(data, &cancel)
            })
        }
        Action::Take(root, stage) => {
            if is_live(root)? {
                return Err("Cannot append to a single-stream session from another stream".into());
            }
            take::record(root, stage, route, exchange)?;
            status(root)
        }
    }
}
