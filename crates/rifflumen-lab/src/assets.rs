//! Library audition and two-IR mixing, isolated from the live rack.
use crate::{analysis, compare, report::escape, write_wave, Frame, Result};
use rifflumen::{
    dsp::db,
    library::{self, Category},
    practice::loudness,
    preset::{Kind, Pedal, Preset},
    Format, Rack,
};
use serde_json::{json, Value};
use std::{fmt::Write, fs, path::Path, time::Instant};

pub fn blend(a: &Path, b: &Path, out: &Path, mix: u8, offset: i32, invert: bool) -> Result<()> {
    let (rate, a) = compare::read_bounded(a, true)?;
    let (other, b) = compare::read_bounded(b, true)?;
    if rate != other || mix > 100 || offset.unsigned_abs() > rate {
        return Err("Match sample rates, mix 0..100 and offset ±1 second".into());
    }
    let da = offset.min(0).unsigned_abs() as usize;
    let db = offset.max(0) as usize;
    let length = (da + a.len()).max(db + b.len());
    if length > 2 * rate as usize {
        return Err("Blended IR would exceed the 2 s cabinet limit".into());
    }
    let mut data = vec![[0_f32; 2]; length];
    let amount = f32::from(mix) / 100.;
    for (shift, signal, gain) in [
        (da, a, 1. - amount),
        (db, b, if invert { -amount } else { amount }),
    ] {
        for (dst, src) in data[shift..].iter_mut().zip(signal) {
            for ch in 0..2 {
                dst[ch] += src[ch] * gain;
            }
        }
    }
    if data.as_flattened().iter().all(|v| v.abs() < 1e-10) {
        return Err("The mix cancels to silence".into());
    }
    let channels = if data.iter().all(|[l, r]| l == r) {
        1
    } else {
        2
    };
    let spec = hound::WavSpec {
        channels,
        sample_rate: rate,
        bits_per_sample: 32,
        sample_format: hound::SampleFormat::Float,
    };
    let mut writer =
        hound::WavWriter::new(std::io::BufWriter::new(fs::File::create_new(out)?), spec)?;
    for frame in data {
        for v in frame.into_iter().take(channels as usize) {
            writer.write_sample(v)?
        }
    }
    writer.finalize()?;
    Ok(())
}

fn audition(path: &Path, kind: Kind, out: &Path) -> Result<Value> {
    if fs::metadata(path)?.len() > 64 * 1024 * 1024 {
        return Err("Asset exceeds 64 MiB".into());
    }
    let info = if kind == Kind::Nam {
        let n: Value = serde_json::from_reader(std::io::BufReader::new(fs::File::open(path)?))?;
        let m = &n["metadata"];
        json!({"architecture":n["architecture"],"rate":n["sample_rate"],"name":m["name"],"gear":m["gear_type"],"gain":m["gain"],"maker":m["gear_make"],"tone":m["tone_type"]})
    } else {
        let ir = rifflumen::inspect_ir(path)?;
        json!({"rate":ir.rate,"taps":ir.taps,"period":ir.period})
    };
    let rate = if kind == Kind::Nam {
        info["rate"].as_f64().unwrap_or(48000.) as u32
    } else {
        48000
    };
    let mut p = Preset::empty("Preview");
    p.lanes[0].push(Pedal::asset(kind, path.into()));
    let mut rack = Rack::prepare(&p, Format { rate, size: 128 })?;
    let mut wet: Vec<Frame> = loudness::reference(rate)
        .into_iter()
        .map(|v| [v; 2])
        .collect();
    wet.resize(wet.len().next_multiple_of(128), [0.; 2]);
    let now = Instant::now();
    for block in wet.as_chunks_mut::<128>().0 {
        rack.process(block)
    }
    let us = now.elapsed().as_secs_f64() * 1e6 / (wet.len() / 128) as f64;
    if !wet.as_flattened().iter().all(|s| s.is_finite()) {
        return Err("Non-finite output".into());
    }
    let m = analysis::measure(&wet, rate, None);
    let gain = (-21. - m.lufs.unwrap_or(m.rms_dbfs))
        .min(-1. - m.peak_dbfs)
        .min(18.);
    write_wave(out, wet.into_iter().map(|x| x.map(|v| v * db(gain))), rate)?;
    Ok(
        json!({"metadata":info,"render_rate":rate,"mean_us":us,"preview_db":gain,"peak_dbfs":m.peak_dbfs}),
    )
}

pub fn catalog(root: &Path, out: &Path) -> Result<()> {
    if !root.is_dir() {
        return Err("Library not found".into());
    }
    let mut files = Vec::new();
    for (tab, kind) in [(Category::Model, Kind::Nam), (Category::Cabinet, Kind::Ir)] {
        files.extend(library::scan(root, tab)?.into_iter().map(|p| (kind, p)));
    }
    fs::create_dir(out)?;
    let mut rows = vec![];
    let mut html = String::from(
        r#"<!doctype html><html lang="en"><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1"><title>RiffLumen · Auditions</title>
<style>body{background:#10151d;color:#f4f4ed;font:16px/1.6 system-ui;margin:5% auto;padding:0 4%;max-width:1050px}b{letter-spacing:.14em;color:#70dfb8}input{box-sizing:border-box;width:100%;background:#1d2531;border:1px solid #576676;color:white;padding:12px;font:inherit}article{padding:20px 0;border-bottom:1px solid #425064;overflow-wrap:anywhere}audio{width:min(100%,380px);display:block;margin-top:8px}small{color:#afbdce}em{color:#ffb06b}</style><b>RIFFLUMEN &nbsp; / &nbsp; LAB</b><h1>Asset auditions</h1><p>128 frames · Same dry plucks · Preview-only gain compensation</p><input type="search" aria-label="Filter assets" placeholder="Search by name, gear, tone or architecture">"#,
    );
    for (i, (kind, path)) in files.iter().enumerate() {
        let name = path.strip_prefix(root)?.to_string_lossy();
        let file = format!("{i:04}.wav");
        write!(html, "<article><strong>{}</strong><br>", escape(&name))?;
        let mut item = match audition(path, *kind, &out.join(&file)) {
            Ok(mut v) => {
                let meta = v["metadata"]
                    .as_object()
                    .unwrap()
                    .iter()
                    .filter(|(_, v)| !v.is_null())
                    .map(|(k, v)| format!("{k} {v}"))
                    .collect::<Vec<_>>()
                    .join(" · ");
                write!(html,"<small>{} · Rendered at {} Hz · {:.1} µs/block · {:+.1} dB</small><audio preload=none controls src='{file}'></audio>",escape(&meta),v["render_rate"],v["mean_us"].as_f64().unwrap(),v["preview_db"].as_f64().unwrap())?;
                v["preview"] = json!(file);
                v
            }
            Err(err) => {
                write!(html, "<em>{}</em>", escape(&err.to_string()))?;
                json!({"error":err.to_string()})
            }
        };
        item["file"] = json!(name);
        rows.push(item);
        html.push_str("</article>");
    }
    html.push_str(r#"<script>document.querySelector('input').oninput=e=>document.querySelectorAll('article').forEach(a=>a.hidden=!a.textContent.toLowerCase().includes(e.target.value.toLowerCase()));document.addEventListener('play',e=>document.querySelectorAll('audio').forEach(a=>{if(a!==e.target)a.pause()}),true)</script></html>"#);
    fs::write(out.join("assets.json"), serde_json::to_vec_pretty(&rows)?)?;
    fs::write(out.join("index.html"), html)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn signed_offsets_preserve_both_tails_and_cancellation_is_rejected() {
        let dir = tempfile::tempdir().unwrap();
        let src = dir.path().join("src.wav");
        write_wave(&src, [[0.5, -0.5]; 1], 48000).unwrap();
        let dst = dir.path().join("mix.wav");
        assert!(blend(&src, &src, &dst, 50, 0, true).is_err());
        assert!(!dst.exists());
        blend(&src, &src, &dst, 25, -2, true).unwrap();
        let (_, y) = compare::read_bounded(&dst, true).unwrap();
        assert_eq!(y.len(), 3);
        assert_eq!(y[0], [-0.125, 0.125]);
        assert_eq!(y[2], [0.375, -0.375]);
        assert!(blend(&src, &src, &dst, 25, 1, false).is_err());
        let long = dir.path().join("long.wav");
        write_wave(&long, std::iter::repeat_n([0.1; 2], 96000), 48000).unwrap();
        let other = dir.path().join("too-long.wav");
        assert!(blend(&src, &long, &other, 50, 1, false).is_err());
        assert!(!other.exists());
    }
}
