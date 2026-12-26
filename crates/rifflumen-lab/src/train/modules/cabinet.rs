//! Estimate a causal cabinet response from an isolated broadband pair.
//! Only the transport delay is removed. The speaker's phase and absolute gain
//! are part of the IR, so never center the largest peak or normalize the taps.
use rifflumen::{Frame, Result};
use rustfft::{num_complex::Complex64, FftPlanner};
use std::f64::consts::TAU;

pub(super) fn identify(data: &[Frame], rate: u32) -> Result<Vec<f32>> {
    // 42.7 ms at every supported rate. A full second per window gives
    // enough resolution for close resonances without a take-sized FFT.
    let taps = (rate as usize * 2048).div_ceil(48000);
    let n = (rate as usize).next_power_of_two();
    if data.len() < n {
        return Err("Cabinet capture too short after delay removal".into());
    }
    let mut planner = FftPlanner::new();
    let forward = planner.plan_fft_forward(n);
    let inverse = planner.plan_fft_inverse(n);
    let window: Vec<_> = (0..n)
        .map(|i| 0.5 - 0.5 * (TAU * i as f64 / n as f64).cos())
        .collect();
    let mut cross = vec![Complex64::ZERO; n];
    let mut power = vec![0.; n];
    let mut x = cross.clone();
    let mut y = cross.clone();
    let mut scratch = vec![Complex64::ZERO; forward.get_inplace_scratch_len()];
    for chunk in data.windows(n).step_by(n / 2) {
        for (i, &[dry, wet]) in chunk.iter().enumerate() {
            x[i] = Complex64::from(dry as f64 * window[i]);
            y[i] = Complex64::from(wet as f64 * window[i]);
        }
        forward.process_with_scratch(&mut x, &mut scratch);
        forward.process_with_scratch(&mut y, &mut scratch);
        for i in 0..n {
            cross[i] += x[i].conj() * y[i];
            power[i] += x[i].norm_sqr();
        }
    }
    let peak = power.iter().copied().fold(0., f64::max);
    let band = &power[80 * n / rate as usize..10000 * n / rate as usize];
    if peak <= 0. || band.iter().filter(|&&p| p > peak * 1e-6).count() * 10 < band.len() * 9 {
        return Err("Need broadband excitation for a cabinet IR".into());
    }
    for (h, p) in cross.iter_mut().zip(power) {
        *h /= (p + peak * 1e-7) * n as f64;
    }
    inverse.process(&mut cross);
    // A gentle end taper keeps the truncation discontinuity out of the IR.
    Ok(cross[..taps]
        .iter()
        .enumerate()
        .map(|(i, v)| {
            let remaining = ((taps - 1 - i) as f64 / (taps / 8) as f64).min(1.);
            let gain = 0.5 - 0.5 * (remaining * TAU * 0.5).cos();
            (v.re * gain) as f32
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn retains_polarity_direct_arrival_and_late_reflection() -> Result<()> {
        let mut data = crate::excite::signal(true);
        for i in 0..data.len() {
            let at = |k| i.checked_sub(k).map_or(0., |j| data[j][0]);
            data[i][1] = 0.19 * at(0) - 0.8 * at(13) + 0.31 * at(755);
        }
        let ir = identify(&data, 48000)?;
        assert_eq!(ir.len(), 2048);
        for (i, value) in [(0, 0.19), (13, -0.8), (755, 0.31)] {
            assert!((ir[i] - value).abs() < 0.002);
        }
        assert!(identify(&vec![[0.1; 2]; 96000], 48000).is_err());
        Ok(())
    }
}
