//! Coherent sine measurements exclude DC and every harmonic below Nyquist.
//! This measures folded and other non-harmonic energy relative to the
//! harmonics, not the loudness of the output or the amount of distortion.
use rifflumen::{
    preset::{Kind, Pedal, Preset},
    Format, Rack,
};
use rustfft::{num_complex::Complex64, FftPlanner};

fn head(studio: bool, rate: u32, gain: i16) -> Rack {
    let mut board = Preset::empty("Bench");
    board.lanes[0].push(Pedal::new(Kind::Stack).with(&[
        gain,
        60,
        50,
        40,
        45,
        50,
        if studio { 8 } else { 0 },
    ]));
    Rack::prepare(&board, Format { rate, size: 128 }).unwrap()
}

const N: usize = 4096;
fn spectrum(rack: &mut Rack, bin: usize, level: f64) -> (f64, f64, f64) {
    measure_sine::<N>(rack, bin, level, 12)
}

fn measure_sine<const N: usize>(
    rack: &mut Rack,
    bin: usize,
    level: f64,
    cycles: usize,
) -> (f64, f64, f64) {
    rack.reset();
    let sine: Vec<_> = (0..N)
        .map(|i| {
            [(level * (std::f64::consts::TAU * ((i * bin) % N) as f64 / N as f64).sin()) as f32; 2]
        })
        .collect();
    let mut signal = sine.clone();
    for _ in 0..cycles {
        signal.copy_from_slice(&sine);
        for frames in signal.as_chunks_mut::<128>().0 {
            rack.process(frames);
        }
    }
    let mut bins: Vec<_> = signal
        .iter()
        .map(|s| Complex64::new(f64::from(s[0]), 0.))
        .collect();
    FftPlanner::new().plan_fft_forward(N).process(&mut bins);
    let (mut harm, mut other) = (0., 0.);
    for (i, v) in bins[1..N / 2].iter().enumerate() {
        if (i + 1) % bin == 0 {
            harm += v.norm_sqr();
        } else {
            other += v.norm_sqr();
        }
    }
    let fundamental = bins[bin].norm_sqr();
    (
        10. * (other / harm).log10(),
        20. * (bins[bin].norm() * 2. / N as f64).log10(),
        10. * ((harm - fundamental) / fundamental).log10(),
    )
}

#[test]
fn studio_suppresses_foldback_while_preserving_fundamentals() {
    for gain in [50, 80] {
        println!("Gain {gain}");
        for rate in [44100, 48000, 96000] {
            let mut old = head(false, rate, gain);
            let mut new = head(true, rate, gain);
            for base in [71, 153, 201, 271, 341, 431, 511, 611] {
                // Odd bins give a full-length cycle at this power-of-two FFT size.
                let bin = (base * 48000 / rate) as usize | 1;
                let a = spectrum(&mut old, bin, 0.13);
                let b = spectrum(&mut new, bin, 0.13);
                let hz = bin * rate as usize / N;
                // Bound both level and harmonic content: a quieter or clean bypass
                // must not win the residual comparison by dropping the distortion.
                assert!(a.0 - b.0 > 10., "{rate}/{gain}/{hz}: {a:?} vs {b:?}");
                assert!((a.1 - b.1).abs() < 3., "{rate}/{gain}/{hz}: {a:?} vs {b:?}");
                assert!(
                    b.2 > a.2 - 4. && b.2 < a.2 + 11.,
                    "{rate}/{gain}/{hz}: {a:?} vs {b:?}"
                );
                println!("{rate} {hz} Hz    residual {:.1} -> {:.1} dBc, fundamental {:.1} -> {:.1} dBFS, THD {:.1} -> {:.1} dB",a.0,b.0,a.1,b.1,a.2,b.2);
            }
        }
    }
}

#[test]
fn soft_picking_cleans_up_and_sustained_notes_compress() {
    let mut amp = head(true, 48000, 50);
    let light = spectrum(&mut amp, 21, 0.003);
    let hard = spectrum(&mut amp, 21, 0.12);
    assert!(hard.2 > light.2 + 10.);
    assert!(hard.1 > light.1 + 4. && hard.1 < light.1 + 30.);

    // Identical, phase-continuous periods. Allow the audio filters to settle
    // before comparing a fresh burst to its steady level and its recovery.
    amp.reset();
    let mut run = |level: f32, blocks: usize| {
        let mut data = [[0.; 2]; 128];
        for _ in 0..blocks {
            data = std::array::from_fn(|i| {
                [level * (std::f32::consts::TAU * i as f32 / 128.).sin(); 2]
            });
            amp.process(&mut data);
        }
        data.iter().map(|f| f[0] * f[0]).sum::<f32>()
    };
    assert_eq!(run(0., 1), 0.);
    let attack = run(0.1, 3);
    let sustain = run(0.1, 60);
    run(0., 190);
    let next = run(0.1, 3);
    assert!(attack > sustain * 1.04, "{attack} vs {sustain}");
    assert!((next / attack - 1.).abs() < 0.02);
}

#[test]
fn studio_pair_keeps_the_original_strike_available_and_close_in_level() {
    use rifflumen::{practice::loudness, preset::factory};
    let original = factory(4);
    let mut other = original.clone();
    assert_eq!(original.lanes[0][3].kind, Kind::Brit2204);
    assert_eq!(original.lanes[0][4].kind, Kind::V30);
    other.lanes[0][3] = Pedal::new(Kind::Stack).with(&[50, 60, 50, 40, 45, 50, 8]);
    other.lanes[0][4] = Pedal::new(Kind::Speaker).with(&[50, 19, 20001, 16, 0, 0]);
    other.validate().unwrap();
    let fmt = Format {
        rate: 48000,
        size: 128,
    };
    let level = |board| loudness::measure(board, fmt, None).unwrap().unwrap();
    assert!((level(&original) - level(&other)).abs() < 1.);
}

#[test]
fn distortion_reduces_foldback_without_losing_the_driven_tone() {
    // Residual dBc of the previous point clipper (0357e28), measured with
    // these exact odd bins at 32 and 50 dB drive, respectively.
    const SIZE: usize = 8192;
    for (rate, gain, old) in [
        (44100, 32, [-59.53, -37.11, -34.10, -34.34]),
        (44100, 50, [-43.95, -30.37, -26.01, -22.69]),
        (48000, 32, [-65.74, -45.13, -34.87, -34.35]),
        (48000, 50, [-47.12, -32.80, -27.36, -23.27]),
        (96000, 32, [-84.25, -70.66, -58.55, -48.81]),
        (96000, 50, [-69.39, -47.60, -37.79, -32.19]),
    ] {
        let mut board = Preset::empty("Hard clip");
        board.lanes[0].push(Pedal::new(Kind::Distortion).with(&[gain, 55]));
        let mut rack = Rack::prepare(&board, Format { rate, size: 128 }).unwrap();
        for ((hz, fundamental, distortion), baseline) in [
            (830, -8., -9.),
            (3170, -9.1, -15.3),
            (5050, -10.6, -21.),
            (7160, -12.5, -28.),
        ]
        .into_iter()
        .zip(old)
        {
            let bin = (hz * SIZE / rate as usize) | 1;
            let (residual, level, thd) = measure_sine::<SIZE>(&mut rack, bin, 0.13, 3);
            assert!(
                residual < baseline - 6.,
                "{rate}/{gain}/{hz}: {residual} dBc"
            );
            assert!(
                (level - fundamental).abs() < 0.4,
                "{rate}/{gain}/{hz}: {level} dBFS"
            );
            assert!(
                (thd - distortion).abs() < 4.,
                "{rate}/{gain}/{hz}: {thd} dB"
            );
        }
    }
}

#[test]
fn strike_keeps_its_low_end_and_harmonics_without_treble_foldback() {
    // Drive the actual front end, including the input trim, Green Drive
    // and V30. Leave the time effects out of the steady-state spectrum.
    let mut board = rifflumen::preset::factory(4);
    board.lanes[2].clear();
    const SIZE: usize = 8192;
    for rate in [44100, 48000, 96000] {
        let mut rack = Rack::prepare(&board, Format { rate, size: 128 }).unwrap();
        // 701c36c measured -70, -58, -59 and -52 dBc near 830, 1790,
        // 3170 and 3990 Hz at 48 kHz. Absolute limits also cover the other
        // rates, where the bins and pre-existing residuals differ.
        for (hz, ceiling, fundamental, thd) in [
            (110, -86., -17.4, -18.),
            (330, -80., -23.7, -2.5),
            (830, -80., -26., 4.),
            (1790, -75., -20., -8.5),
            (3170, -75., -12.3, -41.5),
            (3990, -70., -13.5, -50.),
        ] {
            let bin = (hz * SIZE / rate as usize) | 1;
            let (residual, level, harmonics) =
                measure_sine::<SIZE>(&mut rack, bin, 0.025, 3 + rate as usize / 24000);
            assert!(residual < ceiling, "{rate}/{hz}: {residual} dBc");
            assert!(
                (level - fundamental).abs() < 1.,
                "{rate}/{hz}: {level} dBFS"
            );
            assert!((harmonics - thd).abs() < 1.5, "{rate}/{hz}: {harmonics} dB");
        }
    }
}

#[test]
fn cabinet_resonances_and_rolloff_follow_the_48k_voicing() {
    let response = |pedal: &Pedal, rate: u32| {
        let mut board = Preset::empty("Cabinet");
        board.lanes[0].push(pedal.clone());
        let mut rack = Rack::prepare(&board, Format { rate, size: 128 }).unwrap();
        let mut ir = vec![[0.; 2]; (rate as usize / 16).next_multiple_of(128)];
        ir[0] = [1.; 2];
        for block in ir.as_chunks_mut::<128>().0 {
            rack.process(block);
        }
        [
            82., 119., 367., 810., 1580., 2460., 3580., 4710., 5900., 15500.,
        ]
        .map(|hz| {
            let step = Complex64::from_polar(1., std::f64::consts::TAU * hz / f64::from(rate));
            let y = ir.iter().rev().fold(Complex64::default(), |sum, frame| {
                sum * step + f64::from(frame[0])
            });
            20. * y.norm().log10()
        })
    };
    for pedal in [
        Pedal::new(Kind::V30),
        Pedal::new(Kind::Speaker),
        Pedal::new(Kind::Speaker).with(&[50, 19, 20001, 1, 1, 2]),
        Pedal::new(Kind::Speaker).with(&[50, 19, 20001, 16, 0, 0]),
    ] {
        let reference = response(&pedal, 48000);
        for rate in [32000, 44100, 88200, 96000, 192000] {
            let actual = response(&pedal, rate);
            // A truncated sinc kernel normalized per tap can introduce a
            // high-frequency shelf even when the midrange matches.
            assert!(actual[9] < -46., "{rate}: {} dB", actual[9]);
            for (&gain, target) in actual[..9].iter().zip(reference) {
                assert!((gain - target).abs() < 0.1, "{rate}: {gain} vs {target} dB");
            }
        }
    }
}
