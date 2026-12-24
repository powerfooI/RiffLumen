use crate::{analysis::BANDS, compare::Comparison};
use rifflumen::Result;
use std::{fmt::Write, fs, path::Path};

pub fn save(out: &Path, data: &impl serde::Serialize, body: String) -> Result<()> {
    let html = include_str!("layout.html").replace("<!--content-->", &body);
    fs::write(out.join("report.json"), serde_json::to_vec_pretty(data)?)?;
    fs::write(out.join("index.html"), html)?;
    Ok(())
}

fn curve(values: &[f32], color: &str) -> String {
    let points = values
        .iter()
        .enumerate()
        .map(|(i, v)| {
            format!(
                "{:.2},{:.2}",
                i as f32 * 960. / (values.len() - 1).max(1) as f32,
                -v.clamp(-72., 0.) * 2.
            )
        })
        .collect::<Vec<_>>()
        .join(" ");
    format!(r#"<polyline points="{points}" stroke="{color}" stroke-width="2" fill="none"/>"#)
}

pub fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}
pub fn comparison(r: &Comparison) -> String {
    let (a, b) = (&r.reference, &r.candidate);
    let mut s = format!(
        r#"<h1>Tone comparison</h1><p>{} Hz | {:.2} s overlap | B offset {:+} frames ({:+.2} ms) | Aligned correlation {:+.3}</p>"#,
        r.rate,
        r.frames as f32 / r.rate as f32,
        r.offset_frames,
        r.offset_frames as f32 * 1000. / r.rate as f32,
        r.correlation
    );
    if let Some(hz) = r.tone_hz {
        write!(s, "<p>Harmonic analysis ({hz} Hz sine)</p>").unwrap();
    }
    if r.offset_frames != r.auto_offset_frames {
        write!(
            s,
            "<p>Manual offset applied. Automatic estimate {:+} frames | correlation {:+.3}</p>",
            r.auto_offset_frames, r.auto_correlation
        )
        .unwrap();
    } else if r.correlation.abs() < 0.35 {
        s.push_str(
            "<p class=a>Weak correlation. Check that the takes match and verify the offset.</p>",
        )
    }
    if r.correlation < -0.9 {
        s.push_str("<p class=a>Check for inverted polarity.</p>")
    }
    s.push_str(r#"<section><h2>Listen at matched levels</h2><div class="pair">"#);
    for (i, (label, file)) in [("A — Reference", "a"), ("B — Candidate", "b")]
        .into_iter()
        .enumerate()
    {
        write!(s,r#"<div class={file}>{label} &nbsp; {:+.2} dB<br><small>{}</small><audio preload="metadata" controls src="{file}.wav"></audio></div>"#,r.playback_db[i],escape(&r.files[i])).unwrap()
    }
    s.push_str(r#"</div><a href="ab.wav" download>Download A then B</a> | <a href="report.json">Raw measurements</a></section>
    <section><h2>Original levels and dynamics</h2><table><tr><th>Metric</th><th class=a>Reference</th><th class=b>Candidate</th><th>B − A</th></tr>"#);
    for (label, x, y) in [
        ("Integrated (LUFS)", a.lufs, b.lufs),
        ("Peak (dBFS)", Some(a.peak_dbfs), Some(b.peak_dbfs)),
        ("RMS (dBFS)", Some(a.rms_dbfs), Some(b.rms_dbfs)),
        ("Crest (dB)", Some(a.crest_db), Some(b.crest_db)),
        (
            "Rise (ms)",
            a.rise_ms.map(|n| n as f32),
            b.rise_ms.map(|n| n as f32),
        ),
        (
            "Decay (ms)",
            a.decay_ms.map(|n| n as f32),
            b.decay_ms.map(|n| n as f32),
        ),
        ("THD (%)", a.thd_percent, b.thd_percent),
    ] {
        if label.starts_with("THD") && r.tone_hz.is_none() {
            continue;
        }
        let show = |v: Option<f32>| v.map_or("—".into(), |f| format!("{f:.3}"));
        write!(
            s,
            "<tr><td>{label}</td><td>{}</td><td>{}</td><td>{}</td></tr>",
            show(x),
            show(y),
            show(x.zip(y).map(|(a, b)| b - a))
        )
        .unwrap()
    }
    s.push_str("</table><p>Rise spans the first −20 to −1 dB crossings. Decay spans the final −6 to −40 dB crossings relative to each peak envelope. A dash means the measurement is unavailable.</p></section>");
    write!(s,r#"<section><h2>Envelope (0 to −72 dBFS)</h2><svg viewBox="0 0 960 145">{}{}</svg></section>"#,curve(&a.envelope_db,"#ffbf74"),curve(&b.envelope_db,"#59ddbd")).unwrap();
    s.push_str("<section><h2>Energy by band (dB relative to total)</h2>");
    for (i, label) in BANDS.iter().enumerate() {
        write!(s, "<div class=band><span>{label} Hz</span><div>").unwrap();
        for (v, c) in [(a.bands_db[i], "a"), (b.bands_db[i], "b")] {
            write!(
                s,
                r#"<div class={c}><i style="width:{:.2}%"></i>{v:.1}</div>"#,
                (v + 72.).clamp(0., 72.) * 1.2
            )
            .unwrap();
        }
        s.push_str("</div></div>");
    }
    s.push_str("</section><script>for(const el of document.querySelectorAll('audio'))el.onplay=()=>{for(const other of document.querySelectorAll('audio'))if(other!==el&&!other.paused){el.currentTime=other.currentTime;other.pause()}}</script>");
    s
}
