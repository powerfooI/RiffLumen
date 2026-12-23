use super::Report;
use crate::report::escape;
use std::fmt::Write;

pub(super) fn page(report: &Report) -> String {
    let data = &report.measured;
    let status = report.verdict();
    let unchanged = report.changes() == 0;
    let style = match (report.compared, unchanged) {
        (false, _) => "",
        (true, true) => "b",
        (true, false) => "a",
    };
    let mut page = format!(
        r#"<h1>Tone regression</h1>
    <p>{} Hz · {} frames · {} presets · {} renders · {} build</p>
    <section><h2 class="{style}">{status}</h2>
    <p>Each signal runs for two seconds followed by two seconds of decay. Open a preset for levels and DSP timings.</p>"#,
        data.rate,
        data.block,
        data.tones.len(),
        report.cases.len(),
        if report.debug_build {
            "Debug"
        } else {
            "Release"
        }
    );
    for name in &report.missing {
        write!(page, "<div class=a>Missing preset · {}</div>", escape(name)).unwrap();
    }
    for case in report.cases.iter().filter(|c| !c.changes.is_empty()) {
        write!(
            page,
            "<div class=a>{} · {} · {}</div>",
            escape(&case.preset),
            case.probe.name(),
            case.changes.join(", ")
        )
        .unwrap();
    }
    let worst = report
        .cases
        .iter()
        .map(|c| c.timing.p99_us)
        .fold(0., f64::max);
    let late: usize = report.cases.iter().map(|c| c.timing.over_budget).sum();
    write!(
        page,
        r#"<p>Slowest P99 {worst:.1} µs of {:.1} µs per block · Late blocks {late}.
        Offline DSP timing excludes device latency and never affects the verdict.</p>
        <a href="report.json">Measurements</a> · <a href="baseline.json">Audio baseline</a></section>"#,
        report.budget_us
    ).unwrap();
    if report.cases.iter().any(|c| c.file.is_some()) {
        page.push_str("<p>WAV files contain raw floating-point output. Peaks can exceed 0 dBFS. Use Lab compare for level-matched listening.</p>");
    }
    page.push_str("<p>THD uses a sustained 1 kHz tone. A high reading can be intentional on driven sounds. Side is the RMS level of (L − R) / 2.</p>");
    for cases in report.cases.chunk_by(|a, b| a.preset == b.preset) {
        let name = &cases[0].preset;
        let changed = cases.iter().any(|c| !c.changes.is_empty());
        let expanded = changed || (unchanged && name == &report.cases[0].preset);
        let result = if changed {
            "Review"
        } else if report.compared {
            "Pass"
        } else {
            "Captured"
        };
        let open = if expanded { "open" } else { "" };
        let style = if changed { "a" } else { "b" };
        let title = escape(name);
        write!(
            page,
            r#"<section><details {open}><summary style="cursor:pointer"><strong>{title}</strong> · <span class="{style}">{result}</span></summary>
            <table><thead><tr><th>Signal</th><th>Peak dBFS</th><th>RMS</th><th>LUFS</th>
            <th>Side</th><th>THD %</th><th>P99 µs</th><th>Late</th></tr></thead><tbody>"#
        ).unwrap();
        for case in cases {
            let tone = &data.tones[name][&case.probe];
            let m = &tone.audio;
            let signal = case.probe.name();
            let link = match &case.file {
                Some(file) => format!(r#"<a download href="{file}">{signal} ↓</a>"#),
                None => signal.to_owned(),
            };
            let optional = |x: Option<f32>| x.map_or_else(|| "—".to_owned(), |x| format!("{x:.2}"));
            write!(
                page,
                r#"<tr class="{}"><td>{link}</td><td>{:.1}</td><td>{:.1}</td><td>{}</td>
                <td>{:.1}</td><td>{}</td><td>{:.1}</td><td>{}</td></tr>"#,
                if case.changes.is_empty() { "" } else { "a" },
                m.peak_dbfs,
                m.rms_dbfs,
                optional(m.lufs),
                tone.stereo_dbfs[2],
                optional(m.thd_percent),
                case.timing.p99_us,
                case.timing.over_budget
            )
            .unwrap();
        }
        page.push_str("</tbody></table></details></section>");
    }
    page
}
