//! Replay local DI captures through frozen rigs. This path never calls the
//! optimizer: original and candidate must stand on their own.
use crate::{
    bench::{self, Timing},
    report,
};
use rifflumen::{
    library,
    preset::{self, Kind, Pedal, Preset},
    tone_match::{self, Comparison, Distance, ListeningSet},
    Format, Result,
};
use rifflumen_lab::archive::{self, Manifest, Origin, Pair};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, fmt::Write, fs, path::Path};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Case {
    id: String,
    pair: String,
    original: String,
    candidate: String,
    offset_frames: Option<isize>,
}

pub(crate) struct Trial {
    pub id: String,
    pub pair: Pair,
    pub original: Preset,
    pub candidate: Preset,
    pub offset_frames: Option<isize>,
}

#[derive(Serialize, Deserialize)]
pub(crate) struct Row {
    audio: Manifest,
    pub fixed: Comparison,
    timing: [Timing; 2],
    pub changes: Vec<String>,
    prior: Option<Distance>,
}
#[derive(Serialize, Deserialize)]
struct Report {
    schema: u8,
    block: usize,
    rows: BTreeMap<String, Row>,
}

pub(crate) fn board(root: &Path, spec: &str) -> Result<Preset> {
    let mut b = preset::factory(4);
    match spec {
        "strike" => (),
        "strike-picks" | "strike-amp" | "strike-drive" => {
            for p in &mut b.lanes[0] {
                p.pick_response = match p.kind {
                    Kind::GreenDrive => spec != "strike-amp",
                    Kind::Brit2204 => spec != "strike-drive",
                    _ => false,
                };
            }
        }
        s if s.ends_with(".nam") => {
            b = Preset::empty("Model");
            b.lanes[0].push(Pedal::asset(Kind::Nam, root.join(s)));
        }
        _ => return library::load(&root.join(spec)),
    }
    Ok(b)
}

const LABELS: [&str; 8] = [
    "Spectrum", "Envelope", "Loudness", "Crest", "Stereo", "Returns", "Attack", "Sustain",
];
const TOL: [f32; 8] = [0.25, 0.25, 0.5, 0.5, 1., 0.5, 0.5, 0.5];
fn values(v: &Distance) -> [Option<f32>; 8] {
    [
        Some(v.spectrum_db),
        Some(v.envelope_db),
        Some(v.loudness_lu),
        Some(v.crest_db),
        Some(v.stereo_db),
        v.returns_db,
        v.attack_db,
        v.sustain_db,
    ]
}
fn changes(before: &Distance, after: &Distance) -> Vec<String> {
    values(before)
        .into_iter()
        .zip(values(after))
        .enumerate()
        .filter_map(|(i, pair)| match pair {
            (Some(a), Some(b)) if b.abs() > a.abs() + TOL[i] => Some(LABELS[i].to_owned()),
            (Some(_), None) => Some(format!("Missing {}", LABELS[i])),
            _ => None,
        })
        .collect()
}
fn listen(out: &Path, n: usize, clips: ListeningSet) -> Result<String> {
    let mut body = String::new();
    let flip = std::collections::hash_map::RandomState::new();
    let swapped = !std::hash::BuildHasher::hash_one(&flip, n).is_multiple_of(2);
    let order = if swapped { [0, 2, 1] } else { [0, 1, 2] };
    for (pos, name) in ["Reference", "A", "B"].iter().enumerate() {
        let audio: Vec<_> = (0..clips.frames())
            .map(|i| clips.sample(order[pos], i))
            .collect();
        let file = format!("take-{n}-{pos}.wav");
        crate::write_wave(&out.join(&file), audio, clips.rate())?;
        write!(
            body,
            r#"<label>{name}<audio preload="metadata" controls src="{file}"></audio></label>"#
        )?;
    }
    let key = if swapped { "B" } else { "A" };
    write!(body,"<details><summary>Reveal sources</summary>Original is {key}. Matched to {:.1} LUFS.</details>",clips.lufs())?;
    Ok(body)
}

pub fn run(input: &Path, out: &Path, options: &[String]) -> Result<()> {
    let mut args = options.iter();
    let mut baseline = None;
    let mut audition = false;
    while let Some(k) = args.next() {
        match k.as_str() {
            "--listen" => audition = true,
            "--baseline" if baseline.is_none() => {
                baseline = Some(serde_json::from_slice::<Report>(&fs::read(
                    args.next().ok_or(crate::HELP)?,
                )?)?)
            }
            _ => return Err(crate::HELP.into()),
        }
    }
    let cases: Vec<Case> = serde_json::from_slice(&fs::read(input)?)?;
    let root = input.parent().ok_or("Missing bank directory")?;
    let trials = cases.into_iter().map(|case| {
        Ok(Trial {
            id: case.id,
            pair: archive::load(&root.join(case.pair))?,
            original: board(root, &case.original)?,
            candidate: board(root, &case.candidate)?,
            offset_frames: case.offset_frames,
        })
    });
    evaluate(trials, out, audition, baseline).map(|_| ())
}

/// Review a frozen candidate in memory before deciding whether to save a preset.
pub(crate) fn review(trial: Trial, out: &Path, listen: bool) -> Result<Row> {
    let report = evaluate(std::iter::once(Ok(trial)), out, listen, None)?;
    report
        .rows
        .into_values()
        .next()
        .ok_or_else(|| "Missing review result".into())
}

fn evaluate(
    cases: impl ExactSizeIterator<Item = Result<Trial>>,
    out: &Path,
    audition: bool,
    baseline: Option<Report>,
) -> Result<Report> {
    if cases.len() == 0 {
        return Err("Empty reference bank".into());
    }
    let mut result = Report {
        schema: 1,
        block: 128,
        rows: BTreeMap::new(),
    };
    if let Some(b) = &baseline {
        if b.schema != result.schema || b.block != result.block || b.rows.len() != cases.len() {
            return Err("Incompatible reference bank or baseline".into());
        }
    }
    archive::create_dir(out)?;
    let mut html=String::from("<h1>Reference check</h1><p>Same DI and alignment for both renders. Smaller absolute errors are better. All units in dB except loudness (LU). A dash means insufficient evidence.</p>");
    let mut failed = false;
    for (n, case) in cases.enumerate() {
        let case = case?;
        if result.rows.contains_key(&case.id) || case.id.trim().is_empty() {
            return Err("Duplicate or empty reference ID".into());
        }
        let pair = case.pair;
        let format = Format {
            rate: pair.meta.rate,
            size: result.block,
        };
        let earlier = baseline
            .as_ref()
            .map(|b| b.rows.get(&case.id).ok_or("Missing baseline ID"))
            .transpose()?;
        if let Some(row) = earlier {
            if row.audio.sha256 != pair.meta.sha256
                || row.audio.origin != pair.meta.origin
                || case
                    .offset_frames
                    .is_some_and(|v| v != row.fixed.offset_frames)
            {
                return Err("Different reference audio or timing anchor".into());
            }
        }
        let mut dry = pair.dry;
        let len = dry.len();
        dry.resize(len.next_multiple_of(format.size), [0.; 2]);
        let budget = 1e6 * format.size as f64 / format.rate as f64;
        let render = |rig: &Preset| bench::process(&case.id, rig, format, &dry, budget);
        let (x, t0) = render(&case.original)?;
        let (y, t1) = render(&case.candidate)?;
        let anchor = earlier
            .map(|r| r.fixed.offset_frames)
            .or(case.offset_frames);
        let (fixed, clips) = tone_match::compare_fixed(
            format.rate,
            &dry[..len],
            &pair.target,
            &x[..len],
            &y[..len],
            anchor,
            audition,
        )
        .map_err(|e| format!("{} | {e}", case.id))?;
        let prior = earlier.map(|r| r.fixed.candidate.clone());
        let changes = changes(prior.as_ref().unwrap_or(&fixed.original), &fixed.candidate);
        let title = report::escape(&case.id);
        let source = match pair.meta.origin {
            Origin::Device => "Device",
            Origin::Synthetic => "Synthetic",
            Origin::Imported => "Imported",
        };
        let status = if changes.is_empty() {
            "No regression flags".to_owned()
        } else {
            failed = true;
            changes.join(", ")
        };
        println!("{} | {source} | {status}", case.id);
        write!(html,"<section><h2 class=facts>{title}<small>{source}</small></h2><p class=facts><span>{} Hz</span><span>Offset {} samples</span><span>{} picks per group</span><span>P99 {:.1} → {:.1} µs</span></p><table><tr><th>Render</th>",format.rate,fixed.offset_frames,fixed.picks_per_group,t0.p99_us,t1.p99_us)?;
        for label in LABELS {
            write!(html, "<th>{label}</th>")?;
        }
        html.push_str("</tr>");
        for (name, data) in [
            ("Original", Some(&fixed.original)),
            ("Previous", prior.as_ref()),
            ("Candidate", Some(&fixed.candidate)),
        ] {
            if let Some(data) = data {
                write!(html, "<tr><td>{name}</td>")?;
                for val in values(data) {
                    if let Some(x) = val {
                        write!(html, "<td>{x:.2}</td>")?
                    } else {
                        html.push_str("<td>—</td>")
                    }
                }
                html.push_str("</tr>");
            }
        }
        let color = if changes.is_empty() { "b" } else { "a" };
        write!(html, r#"</table><p class="{color}">{status}</p>"#)?;
        if let Some(clips) = clips {
            html.push_str(&listen(out, n, clips)?)
        }
        html.push_str("</section>");
        result.rows.insert(
            case.id.clone(),
            Row {
                audio: pair.meta,
                fixed,
                timing: [t0, t1],
                changes,
                prior,
            },
        );
    }
    if audition {
        // Never let the previous source keep playing under a comparison.
        html.push_str(
            r#"<script>
        const players = document.querySelectorAll("audio");
        for (const player of players) player.addEventListener("play", () => {
            for (const other of players) {
                if (other === player || other.paused) continue;
                other.pause();
                if (other.closest("section") === player.closest("section"))
                    player.currentTime = other.currentTime;
            }
        });
        </script>"#,
        );
    }
    report::save(out, &result, html)?;
    if failed && baseline.is_some() {
        return Err("Reference regression. Review report.json".into());
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn synthetic_bank_rejects_drift_and_disjoint_audio_and_does_not_export_by_default() -> Result<()>
    {
        let root = tempfile::tempdir()?;
        let dir = root.path();
        let pair = dir.join("pair");
        let format = Format {
            rate: 48000,
            size: 128,
        };
        let mut di = crate::signals::Probe::Strum.signal(format);
        di.truncate(2 * 48000);
        let flat = Preset::empty("Flat");
        let mut quieter = flat.clone();
        quieter.level_db = -6;
        library::save(&flat, &dir.join("flat.json"), false)?;
        library::save(&quieter, &dir.join("low.json"), false)?;
        let (wet, _) = bench::process("flat", &flat, format, &di, 2600.)?;
        let mut target = vec![[0.; 2]; di.len()];
        target[63..].copy_from_slice(&wet[..di.len() - 63]);
        archive::save(&pair, Origin::Synthetic, 48000, &di, &target)?;
        let bank = dir.join("bank.json");
        let case = |trial: &str| {
            fs::write(&bank,serde_json::json!([{"pair":"pair","id":"<test>","original":"flat.json","candidate":trial}]).to_string())
        };
        case("flat.json")?;
        let out = dir.join("first");
        run(&bank, &out, &[])?;
        assert_eq!(fs::read_dir(&out)?.count(), 2);
        let path = out.join("report.json");
        let result: Report = serde_json::from_slice(&fs::read(&path)?)?;
        let row = &result.rows["<test>"];
        assert_eq!(row.fixed.offset_frames, 63);
        assert!(row.fixed.original.spectrum_db < 0.001);
        assert!(fs::read_to_string(out.join("index.html"))?.contains("&lt;test&gt;"));
        let baseline = ["--baseline".into(), path.display().to_string()];
        case("low.json")?;
        let bad = dir.join("bad");
        assert!(run(&bank, &bad, &baseline).is_err());
        let result: Report = serde_json::from_slice(&fs::read(bad.join("report.json"))?)?;
        assert_eq!(result.rows["<test>"].changes, ["Loudness"]);
        let mut unrelated = target;
        unrelated[65000..].fill([0.; 2]);
        assert!(
            tone_match::compare_fixed(48000, &di, &unrelated, &wet, &wet, None, false).is_err()
        );
        Ok(())
    }
}
