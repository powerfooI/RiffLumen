//! Coherent steady-state and transient tests complement the full-chain
//! suite. Disable time effects: modulation and room tails are not aliasing.
use crate::{bench, report, verify};
use rifflumen::{
    tone_match::{power, power_db},
    Format, Frame, Result,
};
use rustfft::{num_complex::Complex64, FftPlanner};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, f64::consts::TAU, fmt::Write, fs, path::Path};

#[derive(Serialize, Deserialize)]
struct Reading {
    fundamental_dbfs: f32,
    thd_db: f32,
    single_residual_dbc: f32,
    two_tone_residual_dbc: f32,
    attack_span_db: f32,
    hard_attack_dbfs: f32,
    sustain_dbfs: f32,
    tail_dbfs: f32,
}
impl Reading {
    fn values(&self) -> [f32; 8] {
        [
            self.fundamental_dbfs,
            self.thd_db,
            self.single_residual_dbc,
            self.two_tone_residual_dbc,
            self.attack_span_db,
            self.hard_attack_dbfs,
            self.sustain_dbfs,
            self.tail_dbfs,
        ]
    }
}
const LABELS: [&str; 8] = [
    "Fundamental",
    "THD",
    "Foldback proxy",
    "IMD proxy",
    "Pick span",
    "Attack",
    "Sustain",
    "Tail",
];
const N: usize = 8192;
fn coherent(data: &[Frame], freqs: &[usize]) -> Result<(f32, f32, f32)> {
    let mut bins: Vec<_> = data[data.len() - N..]
        .iter()
        .map(|s| Complex64::new(f64::from(s[0]), 0.))
        .collect();
    FftPlanner::new().plan_fft_forward(N).process(&mut bins);
    let (mut base, mut harmonics, mut other) = (0., 0., 0.);
    for (i, v) in bins.iter().enumerate().take(N / 2).skip(1) {
        let p = v.norm_sqr();
        if freqs.contains(&i) {
            base += p
        } else if freqs.iter().any(|k| i % k == 0) {
            harmonics += p
        } else {
            other += p
        }
    }
    if base < 1e-12 {
        return Err("Silent or missing fundamental".into());
    }
    Ok((
        power_db(4. * base / (N * N) as f64),
        power_db(harmonics / base),
        power_db(other / (base + harmonics)),
    ))
}
fn measure(mode: &str, rate: u32) -> Result<Reading> {
    let fmt = Format { rate, size: 128 };
    let mut board = verify::board(Path::new("."), mode)?;
    board.lanes[2].clear();
    let render = |input: &[Frame]| {
        bench::process(mode, &board, fmt, input, 1e6 * 128. / rate as f64).map(|a| a.0)
    };
    let tone = |hz: &[f64]| -> Result<(f32, f32, f32)> {
        let bins: Vec<_> = hz
            .iter()
            .map(|f| (f * N as f64 / rate as f64).round() as usize)
            .collect();
        let signal: Vec<_> = (0..N)
            .map(|i| {
                let sum = bins
                    .iter()
                    .map(|k| (TAU * ((i * k) % N) as f64 / N as f64).sin())
                    .sum::<f64>();
                [(0.032 * sum / bins.len() as f64) as f32; 2]
            })
            .collect();
        // One second of settling before reading the last complete period.
        coherent(
            &render(&signal.repeat((rate as usize).div_ceil(N) + 1))?,
            &bins,
        )
    };
    let (fundamental_dbfs, thd_db, single_residual_dbc) = tone(&[3170.])?;
    let two_tone_residual_dbc = tone(&[217., 311.])?.2;
    let ms = |n: usize| n * rate as usize / 1000;
    let pluck = |db: f64| {
        let s: Vec<_> = (0..ms(400usize).next_multiple_of(128))
            .map(|i| {
                let t = i as f64 / rate as f64;
                [(10f64.powf(db / 20.)
                    * (TAU * 110. * t).sin()
                    * (t * 1000.).min(1.)
                    * (-t / 0.14).exp()) as f32; 2]
            })
            .collect();
        render(&s)
    };
    let metric = |s: &[Frame], lo, hi| {
        let x = &s[ms(lo)..ms(hi)];
        power_db(x.iter().copied().map(power).sum::<f64>() / x.len() as f64)
    };
    let hard = pluck(-24.)?;
    let hard_attack_dbfs = metric(&hard, 0, 20);
    Ok(Reading {
        fundamental_dbfs,
        thd_db,
        single_residual_dbc,
        two_tone_residual_dbc,
        attack_span_db: hard_attack_dbfs - metric(&pluck(-36.)?, 0, 20),
        hard_attack_dbfs,
        sustain_dbfs: metric(&hard, 100, 200),
        tail_dbfs: metric(&hard, 300, 400),
    })
}

#[derive(Serialize, Deserialize)]
struct Baseline {
    schema: u8,
    rows: BTreeMap<String, Reading>,
}
// Keep the stored case IDs compatible with existing baseline files.
fn case_parts(id: &str) -> (&str, &str) {
    id.split_once(" / ").unwrap_or((id, ""))
}

impl Baseline {
    fn regressions(&self, old: &Self) -> Result<Vec<String>> {
        if old.schema != self.schema || !self.rows.keys().eq(old.rows.keys()) {
            return Err("Wrong quality baseline schema or case list".into());
        }
        let mut flags = vec![];
        for (id, reading) in &self.rows {
            for (i, (v, o)) in reading
                .values()
                .into_iter()
                .zip(old.rows[id].values())
                .enumerate()
            {
                // Residual improvement is fine if the intended harmonics,
                // gain and envelope stay close to their own baseline.
                let drift = match i {
                    2 | 3 => v.max(-90.) > o.max(-90.) + 1.,
                    1 => (v - o).abs() > 0.75,
                    _ => (v - o).abs() > 0.4,
                };
                if drift {
                    let (rig, hz) = case_parts(id);
                    flags.push(format!(
                        "{rig}  {hz} Hz    {}    {o:.2} → {v:.2}",
                        LABELS[i]
                    ))
                }
            }
        }
        Ok(flags)
    }
}

pub fn run(out: &Path, args: &[String]) -> Result<()> {
    let baseline = match args {
        [] => Some(serde_json::from_str::<Baseline>(include_str!(
            "baseline.json"
        ))?),
        [a] if a == "--capture" => None,
        [a, p] if a == "--baseline" => Some(serde_json::from_slice(&fs::read(p)?)?),
        _ => return Err(crate::HELP.into()),
    };
    fs::create_dir(out)?;
    let mut current = Baseline {
        schema: 1,
        rows: BTreeMap::new(),
    };
    for mode in ["strike", "strike-picks"] {
        for rate in [44100, 48000, 96000] {
            current
                .rows
                .insert(format!("{mode} / {rate}"), measure(mode, rate)?);
        }
    }
    let flags = baseline
        .as_ref()
        .map(|b| current.regressions(b))
        .transpose()?
        .unwrap_or_default();
    let status = if baseline.is_none() {
        "Capture only"
    } else if flags.is_empty() {
        "All checks passed"
    } else {
        "Regression detected"
    };
    let mut html=format!("<h1>Drive and dynamics</h1><p class=facts><strong>{status}</strong><span>128 frames</span><span>Time effects off</span></p><section><table><tr><th>Rig</th><th>Hz</th>");
    for name in LABELS {
        write!(html, "<th>{name}</th>")?;
    }
    html.push_str("</tr>");
    for (name, row) in &current.rows {
        let (rig, hz) = case_parts(name);
        write!(html, "<tr><td>{rig}</td><td>{hz}</td>")?;
        for v in row.values() {
            write!(html, "<td>{v:.2}</td>")?;
        }
        html.push_str("</tr>");
    }
    html.push_str("</table><p>Levels in dBFS. THD and pick span in dB. Residuals in dBc include other non-harmonic energy. These probes do not measure hardware similarity.</p></section>");
    for flag in &flags {
        write!(html, "<p class=a>{flag}</p>")?;
    }
    serde_json::to_writer_pretty(fs::File::create_new(out.join("baseline.json"))?, &current)?;
    report::save(
        out,
        &serde_json::json!({"measured":current,"status":status,"flags":flags}),
        html,
    )?;
    println!("Drive and dynamics | {status}");
    if !flags.is_empty() {
        return Err(flags.join(", ").into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn analytical_spectrum_separates_harmonics_and_sidebands() {
        let sine = |i: usize, k: usize| (TAU * (i * k) as f64 / N as f64).sin();
        let data: Vec<_> = (0..N)
            .map(|i| [(0.5 * sine(i, 37) + 0.05 * sine(i, 74) + 0.005 * sine(i, 1111)) as f32; 2])
            .collect();
        let (level, thd, side) = coherent(&data, &[37]).unwrap();
        assert!(
            (level + 6.02).abs() < 0.01 && (thd + 20.).abs() < 0.01 && (side + 40.043).abs() < 0.01
        );
        assert!(coherent(&vec![[0.; 2]; N], &[37]).is_err());
    }
    #[test]
    fn cleaner_but_flattened_is_not_a_pass() {
        let base = || serde_json::from_str::<Baseline>(include_str!("baseline.json")).unwrap();
        let mut new = base();
        let row = new.rows.get_mut("strike / 48000").unwrap();
        row.single_residual_dbc -= 5.;
        row.attack_span_db += 2.;
        assert_eq!(new.regressions(&base()).unwrap().len(), 1);
        new.rows.remove("strike / 48000");
        assert!(new.regressions(&base()).is_err());
    }
}
