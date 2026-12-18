//! Offline callback budget probe. Never opens a device or a session.
use rifflumen::{live, practice::loudness, preset::Preset, Format, Result};
use serde::Serialize;
use std::time::Instant;

#[derive(Serialize)]
struct Row {
    frames: usize,
    blocks: usize,
    budget_us: f64,
    mean_us: f64,
    p99_us: f64,
    worst_us: f64,
    over_budget: usize,
    peak: f32,
    rms: f64,
    frames_above_ceiling: usize,
}

fn probe(board: &Preset, format: Format, seconds: usize, input: &[f32]) -> Result<Row> {
    let Format { rate, size } = format;
    let (_control, mut processor) = live::prepare(board, format, 1.)?;
    let blocks = (rate as usize * seconds).div_ceil(size);
    let mut block = vec![[0.; 2]; size];
    let mut times = Vec::with_capacity(blocks);
    let mut peak = 0_f32;
    let mut energy = 0_f64;
    let mut frames_above_ceiling = 0;
    let ceiling = rifflumen::dsp::db(-1.);
    for b in 0..blocks + 32 {
        for (i, frame) in block.iter_mut().enumerate() {
            *frame = [input[(b * size + i) % input.len()]; 2];
        }
        let start = Instant::now();
        processor.process(&mut block, 1., false);
        let elapsed = start.elapsed().as_nanos() as u64;
        if b >= 32 {
            times.push(elapsed);
            for &[l, r] in &block {
                if !l.is_finite() || !r.is_finite() {
                    return Err("Non-finite output".into());
                }
                peak = peak.max(l.abs()).max(r.abs());
                frames_above_ceiling += usize::from(l.abs().max(r.abs()) > ceiling);
                energy += f64::from(l).powi(2) + f64::from(r).powi(2);
            }
        }
        processor.protect(&mut block);
    }
    times.sort_unstable();
    let budget_us = size as f64 * 1e6 / rate as f64;
    Ok(Row {
        frames: size,
        blocks,
        budget_us,
        mean_us: times.iter().sum::<u64>() as f64 / blocks as f64 / 1e3,
        p99_us: times[(99 * blocks).div_ceil(100) - 1] as f64 / 1e3,
        worst_us: times[blocks - 1] as f64 / 1e3,
        over_budget: times
            .iter()
            .filter(|&&x| x as f64 >= budget_us * 1e3)
            .count(),
        peak,
        rms: (energy / (blocks * size * 2) as f64).sqrt(),
        frames_above_ceiling,
    })
}

pub fn run(board: &Preset, rate: u32, seconds: usize) -> Result<()> {
    if !(1..=1800).contains(&seconds) {
        return Err("Use --seconds 1..1800 with doctor".into());
    }
    let input = loudness::reference(rate);
    let mut rows = Vec::new();
    for size in [64, 128, 256, 512] {
        rows.push(probe(board, Format { rate, size }, seconds, &input)?);
    }
    let candidate = rows
        .iter()
        .find(|r| r.over_budget == 0 && r.p99_us < 0.5 * r.budget_us && r.peak > 0.)
        .map(|r| r.frames);
    println!(
        "{}",
        serde_json::to_string_pretty(&serde_json::json!({
            "scope":"offline live DSP, excluding device I/O and monitor protection",
            "preset":board.name,"rate":rate,"seconds_per_size":seconds,"rows":rows,
            "smallest_buffer_to_try":candidate,"hardware_latency_ms":null,"xruns":null
        }))?
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn counts_frames_above_ceiling_before_protection() {
        let row = probe(
            &Preset::empty("test"),
            Format {
                rate: 48000,
                size: 128,
            },
            1,
            &[1.],
        )
        .unwrap();
        assert_eq!(row.blocks, 375);
        assert_eq!(row.frames_above_ceiling, 48000);
        assert!(row.worst_us >= row.p99_us);
    }
}
