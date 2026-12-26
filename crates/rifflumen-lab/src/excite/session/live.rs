//! Operator-controlled takes on a single transport clock.
use super::{calibration, fs, status, take, Path, Result, Route, RATE, STAGES};
use std::io::BufRead;

pub(super) fn run(
    root: &Path,
    route: Route,
    commands: impl BufRead,
    mut exchange: impl FnMut(Vec<f32>) -> Result<Vec<f32>>,
) -> Result<()> {
    let mut frames = 0;
    let mut calibrated = false;
    let failed = std::cell::Cell::new(false);
    let mut send = |data: Vec<f32>| {
        frames += data.len();
        if frames > RATE * 240 {
            failed.set(true);
            return Err("Session send limit exceeded".into());
        }
        eprintln!(
            "Sending {:.1} s | cumulative {:.1} s",
            data.len() as f32 / RATE as f32,
            frames as f32 / RATE as f32
        );
        let result = exchange(data);
        failed.set(result.is_err());
        result
    };
    println!("Silent. Bypass all effects and enter bypass to calibrate. Enter quit to stop.");
    for line in commands.lines() {
        let line = line?;
        let name = line.trim();
        if name == "quit" {
            break;
        }
        if calibrated && name == "verify" {
            let (original, _) = calibration(root)?;
            let check = take::calibrate(route.clone(), &mut send)?;
            super::check_clock(&original, &check)?;
            serde_json::to_writer_pretty(
                fs::File::create_new(root.join("closing-bypass.json"))?,
                &check,
            )?;
            println!("Closing bypass verified. Session ended.");
            return Ok(());
        }
        if !calibrated && name == "bypass" {
            take::record(root, name, route.clone(), &mut send)?;
            fs::File::create_new(root.join("single-stream"))?;
            calibrated = true;
        } else if calibrated && (STAGES.contains(&name) || name == "chain") {
            if let Err(err) = take::record(root, name, route.clone(), &mut send) {
                if failed.get() {
                    return Err(err);
                }
                eprintln!("Rejected {name} | {err}");
            }
        } else {
            eprintln!("No send. Confirm the bypass first, then choose a valid stage.");
        }
        if calibrated {
            status(root)?;
            println!("Silent. Confirm the isolated patch with drive, amp, cab, chain (all three), verify (all bypassed) or quit.");
        }
    }
    Ok(())
}
