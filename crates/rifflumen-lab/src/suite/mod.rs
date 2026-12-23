//! Offline tone checks. Keep machine-dependent timings outside the audio reference.
#[cfg(test)]
mod tests;
mod view;

use crate::signals::{Probe, ALL};
use crate::{
    analysis::{self, Metrics},
    bench::{self, Timing},
    report,
};
use rifflumen::{Format, Frame, Result};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, fs, io::BufWriter, path::Path};

const STANDARD: Format = Format {
    rate: 48000,
    size: 128,
};
const VERSION: u32 = 1;

#[derive(Serialize, Deserialize)]
struct Tone {
    audio: Metrics,
    // An aggregate peak, spectrum and loudness can miss a collapsed stereo image.
    stereo_dbfs: [f32; 3],
}

impl Tone {
    fn measure(output: &[Frame], rate: u32, probe: Probe) -> Self {
        let mut audio = analysis::measure(output, rate, None);
        if probe == Probe::Sine {
            // Center the analysis window in the sustained note, excluding the tail.
            audio.thd_percent =
                analysis::distortion(&output[..2 * rate as usize], rate as usize, 1000.);
        }
        // Preserve the loudest 1 ms peak in each group of four envelope bins.
        audio.envelope_db = audio
            .envelope_db
            .chunks(4)
            .map(|part| part.iter().copied().fold(-120., f32::max))
            .collect();
        let mut energy = [0_f64; 3];
        for &[l, r] in output {
            let (l, r) = (f64::from(l), f64::from(r));
            for (sum, sample) in energy.iter_mut().zip([l, r, (l - r) * 0.5]) {
                *sum += sample * sample;
            }
        }
        let stereo_dbfs =
            energy.map(|e| (10. * (e / output.len() as f64).max(1e-12).log10()) as f32);
        Self { audio, stereo_dbfs }
    }

    fn changes(&self, base: &Self) -> Vec<&'static str> {
        let mut issues = bench::drift(&self.audio, &base.audio);
        for (i, name) in ["left RMS", "right RMS", "side RMS"]
            .into_iter()
            .enumerate()
        {
            if (self.stereo_dbfs[i].max(-65.) - base.stereo_dbfs[i].max(-65.)).abs() > 0.5 {
                issues.push(name);
            }
        }
        let thd_changed = match (self.audio.thd_percent, base.audio.thd_percent) {
            (Some(value), Some(old)) => (value - old).abs() > 0.1_f32.max(old * 0.05),
            (None, None) => false,
            _ => true,
        };
        if thd_changed {
            issues.push("THD")
        }
        issues
    }
}

#[derive(Serialize, Deserialize)]
struct Baseline {
    version: u32,
    rate: u32,
    block: usize,
    tones: BTreeMap<String, BTreeMap<Probe, Tone>>,
}

impl Baseline {
    // One compact line per probe keeps diffs reviewable. Serialize keys as JSON
    // too, since local preset filenames may contain quotes or control characters.
    fn write(&self, path: &Path) -> Result<()> {
        use std::io::Write;
        let mut out = BufWriter::new(fs::File::create_new(path)?);
        write!(
            out,
            r#"{{"version":{},"rate":{},"block":{},"tones":{{"#,
            self.version, self.rate, self.block
        )?;
        for (i, (name, probes)) in self.tones.iter().enumerate() {
            if i > 0 {
                write!(out, ",")?;
            }
            write!(out, "\n  {}: {{", serde_json::to_string(name)?)?;
            for (j, (probe, tone)) in probes.iter().enumerate() {
                if j > 0 {
                    write!(out, ",")?;
                }
                write!(out, "\n    {}: ", serde_json::to_string(probe)?)?;
                serde_json::to_writer(&mut out, tone)?;
            }
            write!(out, "\n  }}")?;
        }
        writeln!(out, "\n}}}}")?;
        out.flush()?;
        Ok(())
    }

    fn validate(&self, format: Format) -> Result<()> {
        if (self.version, self.rate, self.block) != (VERSION, format.rate, format.size) {
            return Err("Tone baseline source version, rate or block size differs".into());
        }
        if self.tones.is_empty() || self.tones.values().any(|row| !row.keys().copied().eq(ALL)) {
            return Err("Incomplete tone baseline. Expected every probe for each preset.".into());
        }
        Ok(())
    }
}

#[derive(Serialize)]
struct Case {
    preset: String,
    probe: Probe,
    timing: Timing,
    file: Option<String>,
    changes: Vec<&'static str>,
}

#[derive(Serialize)]
struct Report {
    measured: Baseline,
    compared: bool,
    debug_build: bool,
    budget_us: f64,
    cases: Vec<Case>,
    missing: Vec<String>,
}

impl Report {
    fn changes(&self) -> usize {
        self.cases
            .iter()
            .filter(|row| !row.changes.is_empty())
            .count()
            + self.missing.len()
    }

    fn verdict(&self) -> String {
        match self.changes() {
            _ if !self.compared => "Capture only".into(),
            0 => "All checks passed".into(),
            1 => "1 change".into(),
            n => format!("{n} changes"),
        }
    }
}

fn save_wav(path: &Path, rate: u32, data: &[Frame]) -> Result<()> {
    let spec = hound::WavSpec {
        channels: 2,
        sample_rate: rate,
        bits_per_sample: 32,
        sample_format: hound::SampleFormat::Float,
    };
    let mut file = hound::WavWriter::new(BufWriter::new(fs::File::create_new(path)?), spec)?;
    for &v in data.as_flattened() {
        file.write_sample(v)?
    }
    file.finalize()?;
    Ok(())
}

pub fn run(bank: &str, out: &Path, opts: &[String]) -> Result<()> {
    let mut format = STANDARD;
    let mut baseline = None;
    let mut audio = false;
    let mut args = opts.iter();
    while let Some(key) = args.next() {
        match key.as_str() {
            "--rate" => format.rate = args.next().ok_or(crate::HELP)?.parse()?,
            "--block" => format.size = args.next().ok_or(crate::HELP)?.parse()?,
            "--audio" => audio = true,
            "--baseline" if baseline.is_none() => {
                let data = fs::read(args.next().ok_or(crate::HELP)?)?;
                baseline = Some(serde_json::from_slice::<Baseline>(&data)?);
            }
            _ => return Err(crate::HELP.into()),
        }
    }
    format.validate()?;
    if baseline.is_none() && bank == "builtin" && format == STANDARD {
        baseline = Some(serde_json::from_str(include_str!("builtin.json"))?);
    }
    if let Some(base) = &baseline {
        base.validate(format)?;
    }
    fs::create_dir(out)?;
    let mut report = Report {
        measured: Baseline {
            version: VERSION,
            rate: format.rate,
            block: format.size,
            tones: BTreeMap::new(),
        },
        compared: baseline.is_some(),
        debug_build: cfg!(debug_assertions),
        budget_us: 1e6 * format.size as f64 / format.rate as f64,
        cases: Vec::new(),
        missing: Vec::new(),
    };
    let signals = ALL.map(|probe| (probe, probe.signal(format)));
    if audio {
        for (probe, signal) in &signals {
            save_wav(
                &out.join(format!("input-{}.wav", probe.name())),
                format.rate,
                signal,
            )?;
        }
    }
    bench::for_each_preset(bank, |id, board| {
        if report.measured.tones.contains_key(&id) {
            return Err(format!("Duplicate preset name: {id}").into());
        }
        let mut tones = BTreeMap::new();
        for (probe, source) in &signals {
            let (output, timing) = bench::process(&id, board, format, source, report.budget_us)?;
            let tone = Tone::measure(&output, format.rate, *probe);
            let changes = match &baseline {
                Some(base) => match base.tones.get(&id) {
                    Some(old) => tone.changes(&old[probe]),
                    None => vec!["added preset"],
                },
                None => Vec::new(),
            };
            let file = if audio {
                let name = format!(
                    "{:03}-{}.wav",
                    report.measured.tones.len() + 1,
                    probe.name()
                );
                save_wav(&out.join(&name), format.rate, &output)?;
                Some(name)
            } else {
                None
            };
            report.cases.push(Case {
                preset: id.clone(),
                probe: *probe,
                timing,
                file,
                changes,
            });
            tones.insert(*probe, tone);
        }
        report.measured.tones.insert(id, tones);
        Ok(())
    })?;
    if let Some(base) = &baseline {
        report.missing = base
            .tones
            .keys()
            .filter(|id| !report.measured.tones.contains_key(*id))
            .cloned()
            .collect();
    }
    report.measured.write(&out.join("baseline.json"))?;
    report::save(out, &report, view::page(&report))?;
    let status = report.verdict();
    println!(
        "{} presets · {} renders · {status} · {}",
        report.measured.tones.len(),
        report.cases.len(),
        out.join("index.html").display()
    );
    if report.changes() > 0 {
        for case in report
            .cases
            .iter()
            .filter(|c| !c.changes.is_empty())
            .take(20)
        {
            eprintln!(
                "{} · {} · {}",
                case.preset,
                case.probe.name(),
                case.changes.join(", ")
            );
        }
        for id in report.missing.iter().take(20) {
            eprintln!("Missing preset · {id}");
        }
        return Err("Tone regression. Inspect the report before updating the baseline.".into());
    }
    Ok(())
}
