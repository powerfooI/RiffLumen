use crate::{
    analysis::{measure, Metrics},
    report,
};
use rifflumen::{
    library,
    practice::loudness,
    preset::{factory, Preset, FACTORY},
    Format, Frame, Rack, Result,
};
use serde::{Deserialize, Serialize};
use std::{
    fmt::Write,
    fs,
    path::{Path, PathBuf},
    time::Instant,
};

#[derive(Serialize, Deserialize)]
struct Row {
    id: String,
    mean_us: f64,
    p99_us: f64,
    max_us: f64,
    over_budget: usize,
    audio: Metrics,
}
#[derive(Serialize, Deserialize)]
struct Report {
    version: u8,
    rate: u32,
    block: usize,
    blocks: usize,
    budget_us: f64,
    debug_build: bool,
    rows: Vec<Row>,
    regressions: Vec<String>,
}

fn files(dir: &Path) -> Result<Vec<PathBuf>> {
    let mut paths = vec![];
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        if entry.file_type()?.is_file()
            && entry
                .path()
                .extension()
                .is_some_and(|x| x.eq_ignore_ascii_case("json"))
        {
            paths.push(entry.path())
        }
    }
    paths.sort();
    if paths.is_empty() {
        return Err("No preset JSON files in directory".into());
    }
    Ok(paths)
}

fn render(
    id: String,
    board: &Preset,
    format: Format,
    source: &[Frame],
    budget: f64,
) -> Result<Row> {
    let mut rack = Rack::prepare(board, format)?;
    let mut block = vec![[0.; 2]; format.size];
    // Warm code and data, then reset the processors for a repeatable take.
    for chunk in source.chunks_exact(format.size).take(32) {
        block.copy_from_slice(chunk);
        rack.process(&mut block);
    }
    rack.reset();
    let mut output = source.to_vec();
    let mut times = Vec::with_capacity(output.len() / format.size);
    for frames in output.chunks_exact_mut(format.size) {
        let start = Instant::now();
        rack.process(frames);
        times.push(start.elapsed().as_secs_f64() * 1e6);
        if frames.as_flattened().iter().any(|x| !x.is_finite()) {
            return Err(format!("Non-finite output in {id} at block {}", times.len()).into());
        }
    }
    times.sort_unstable_by(f64::total_cmp);
    Ok(Row {
        id,
        mean_us: times.iter().sum::<f64>() / times.len() as f64,
        p99_us: times[(times.len() * 99).div_ceil(100) - 1],
        max_us: *times.last().unwrap(),
        over_budget: times.iter().filter(|&&x| x > budget).count(),
        audio: measure(&output, format.rate, None),
    })
}

// Ignore very quiet bands and envelope bins. Small changes near the noise
// floor should not cause failures across CPUs with different FMA support.
fn drift(a: &Metrics, b: &Metrics) -> Vec<&'static str> {
    let mut changes = Vec::new();
    let different = |x: f32, y: f32, floor: f32, tolerance: f32| {
        (x.max(floor) - y.max(floor)).abs() > tolerance
    };
    if different(a.peak_dbfs, b.peak_dbfs, -80., 0.5) {
        changes.push("peak")
    }
    if different(a.rms_dbfs, b.rms_dbfs, -80., 0.25) {
        changes.push("RMS")
    }
    if different(a.lufs.unwrap_or(-80.), b.lufs.unwrap_or(-80.), -80., 0.3) {
        changes.push("LUFS")
    }
    if a.bands_db
        .iter()
        .zip(b.bands_db)
        .any(|(&x, y)| different(x, y, -55., 1.))
    {
        changes.push("spectrum")
    }
    if a.envelope_db.len() != b.envelope_db.len()
        || a.envelope_db
            .iter()
            .zip(&b.envelope_db)
            .filter(|&(&x, &y)| different(x, y, -65., 2.))
            .count()
            > 2
    {
        changes.push("envelope")
    }
    changes
}

fn check(result: &Report, base: &Report) -> Result<Vec<String>> {
    if (result.version, result.rate, result.block, result.blocks)
        != (base.version, base.rate, base.block, base.blocks)
    {
        return Err("Baseline format, source version or duration differs".into());
    }
    let mut changed = Vec::new();
    for row in &result.rows {
        let Some(prev) = base.rows.iter().find(|x| x.id == row.id) else {
            changed.push(format!("Added {}", row.id));
            continue;
        };
        let issues = drift(&row.audio, &prev.audio);
        if !issues.is_empty() {
            changed.push(format!("{} · {}", row.id, issues.join(", ")))
        }
    }
    for row in &base.rows {
        if !result.rows.iter().any(|x| x.id == row.id) {
            changed.push(format!("Missing {}", row.id))
        }
    }
    Ok(changed)
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}
fn page(r: &Report) -> String {
    let mut html = format!(
        r#"<h1>DSP benchmark</h1><p>{} · {} presets · {} Hz · {} frames · {:.1} µs per block</p>
    <p>Ranked by 99th percentile processing time. Each preset runs for {} blocks after warm-up. Times exclude device latency and file loading.</p>"#,
        if r.debug_build { "Debug" } else { "Release" },
        r.rows.len(),
        r.rate,
        r.block,
        r.budget_us,
        r.blocks
    );
    if !r.regressions.is_empty() {
        html.push_str("<section class=a><h2>Audio changes</h2>");
        for msg in &r.regressions {
            write!(html, "<div>{}</div>", escape(msg)).unwrap()
        }
        html.push_str("</section>");
    }
    html.push_str(r#"<section><table><thead><tr><th>Preset</th><th>Mean µs</th><th>P99 µs</th><th>Budget</th><th>Max µs</th><th>Late</th><th>Peak dBFS</th><th>LUFS</th></tr></thead><tbody>"#);
    for row in &r.rows {
        let p = row.p99_us / r.budget_us * 100.;
        let style = if row.over_budget > 0 || row.audio.peak_dbfs >= 0. {
            "a"
        } else {
            "b"
        };
        write!(html,r#"<tr><td>{}</td><td>{:.1}</td><td>{:.1}</td><td class={style}>{p:.1}%</td><td>{:.1}</td><td>{}</td><td>{:.1}</td><td>{}</td></tr>"#,
            escape(&row.id),row.mean_us,row.p99_us,row.max_us,row.over_budget,row.audio.peak_dbfs,row.audio.lufs.map_or("—".to_string(),|x|format!("{x:.1}"))).unwrap();
    }
    html.push_str(r#"</tbody></table></section><p>Amber marks a block over budget or a peak at or above 0 dBFS. <a href="report.json">Full report</a></p>"#);
    html
}

fn source(format: Format) -> Vec<Frame> {
    let mut source: Vec<_> = loudness::reference(format.rate)
        .into_iter()
        .map(|v| [v; 2])
        .collect();
    source.resize(
        (format.rate as usize * 4).div_ceil(format.size) * format.size,
        [0.; 2],
    );
    source
}
pub fn run(bank: &str, out: &Path, opts: &[String]) -> Result<()> {
    let mut format = Format {
        rate: 48000,
        size: 128,
    };
    let mut baseline: Option<Report> = None;
    for pair in opts.chunks(2) {
        match pair {
            [k, n] if k == "--rate" => format.rate = n.parse()?,
            [k, n] if k == "--block" => format.size = n.parse()?,
            [k, n] if k == "--baseline" => {
                baseline = Some(serde_json::from_reader(std::io::BufReader::new(
                    fs::File::open(n)?,
                ))?)
            }
            _ => return Err(crate::HELP.into()),
        }
    }
    format.validate()?;
    if out.try_exists()? {
        return Err("Output already exists".into());
    }
    let source = source(format);
    let budget_us = 1e6 * format.size as f64 / format.rate as f64;
    let mut rows = Vec::new();
    if bank == "builtin" {
        for (i, name) in FACTORY.iter().enumerate() {
            rows.push(render(
                name.to_string(),
                &factory(i),
                format,
                &source,
                budget_us,
            )?);
        }
    } else {
        let dir = if bank == "ampero" {
            library::home().join("presets/Ampero II Stomp")
        } else {
            PathBuf::from(bank)
        };
        for path in files(&dir)? {
            let id = path
                .file_stem()
                .and_then(|x| x.to_str())
                .ok_or("Non-UTF-8 preset name")?
                .to_owned();
            let board = library::load(&path).map_err(|e| format!("{id} · {e}"))?;
            rows.push(render(id, &board, format, &source, budget_us)?);
        }
    }
    rows.sort_by(|a, b| b.p99_us.total_cmp(&a.p99_us));
    let mut r = Report {
        version: 1,
        rate: format.rate,
        block: format.size,
        blocks: source.len() / format.size,
        budget_us,
        debug_build: cfg!(debug_assertions),
        rows,
        regressions: Vec::new(),
    };
    if let Some(base) = baseline {
        r.regressions = check(&r, &base)?;
    }
    fs::create_dir(out)?;
    report::save(out, &r, page(&r))?;
    println!(
        "{} presets · worst P99 {:.1} µs of {budget_us:.1} µs · {} late blocks · {}",
        r.rows.len(),
        r.rows[0].p99_us,
        r.rows.iter().map(|x| x.over_budget).sum::<usize>(),
        out.join("index.html").display()
    );
    if !r.regressions.is_empty() {
        return Err(format!("{} audio changes. See report.", r.regressions.len()).into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn builtin_audio_stays_within_tolerance_independent_of_timing() {
        let gold: std::collections::BTreeMap<String, [f32; 13]> =
            serde_json::from_str(include_str!("builtin.json")).unwrap();
        let format = Format {
            rate: 48000,
            size: 128,
        };
        let dry = source(format);
        assert_eq!(gold.len(), FACTORY.len());
        for (i, &name) in FACTORY.iter().enumerate() {
            let mut row = render(name.into(), &factory(i), format, &dry, 2666.67).unwrap();
            let mut expected = measure(&dry, format.rate, None);
            let target = gold[name];
            expected.peak_dbfs = target[0];
            expected.rms_dbfs = target[1];
            expected.lufs = Some(target[2]);
            expected.bands_db.copy_from_slice(&target[3..]);
            expected.envelope_db.clone_from(&row.audio.envelope_db);
            assert_eq!(drift(&row.audio, &expected), Vec::<&str>::new(), "{name}");
            row.audio.rms_dbfs += 1.;
            assert!(drift(&row.audio, &expected).contains(&"RMS"));
        }
    }
    #[test]
    fn preset_names_are_text_in_reports() {
        assert_eq!(escape("<tag>&"), "&lt;tag&gt;&amp;")
    }
}
