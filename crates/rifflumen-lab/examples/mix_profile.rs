//! cargo run --release -p rifflumen-lab --features profile-mix --example mix_profile
//! Each case has a fresh process. No devices, user audio, or GUI are involved.
use rifflumen::{
    practice::{
        mixdown::{LiveMix, Mixdown},
        Track,
    },
    preset::factory,
    session::Session,
    Format, Result,
};
use std::{
    path::Path,
    process::Command,
    time::{Duration, Instant},
};

const RATE: u32 = 48000;
const SIZE: usize = 128;
const BLOCKS: usize = 5 * RATE as usize / SIZE;
const PERIOD: f64 = SIZE as f64 / RATE as f64;

#[cfg(unix)]
fn usage() -> Result<(f64, f64)> {
    let mut info = std::mem::MaybeUninit::uninit();
    // SAFETY: getrusage fills the entire structure on success.
    if unsafe { libc::getrusage(libc::RUSAGE_SELF, info.as_mut_ptr()) } != 0 {
        return Err(std::io::Error::last_os_error().into());
    }
    let r = unsafe { info.assume_init() };
    let sec = |v: libc::timeval| v.tv_sec as f64 + v.tv_usec as f64 * 1e-6;
    let scale = if cfg!(target_os = "macos") {
        1048576.
    } else {
        1024.
    };
    Ok((
        sec(r.ru_utime) + sec(r.ru_stime),
        r.ru_maxrss as f64 / scale,
    ))
}
#[cfg(not(unix))]
fn usage() -> Result<(f64, f64)> {
    Err("This profiler needs getrusage".into())
}

// A wall-time spike can include preemption. Measure callback-thread CPU
// separately, with both clocks outside the real audio path.
#[cfg(unix)]
fn thread_us() -> Result<f64> {
    let mut ts = std::mem::MaybeUninit::uninit();
    // SAFETY: clock_gettime initializes ts when it returns zero.
    if unsafe { libc::clock_gettime(libc::CLOCK_THREAD_CPUTIME_ID, ts.as_mut_ptr()) } != 0 {
        return Err(std::io::Error::last_os_error().into());
    }
    let ts = unsafe { ts.assume_init() };
    Ok(ts.tv_sec as f64 * 1e6 + ts.tv_nsec as f64 * 1e-3)
}
#[cfg(not(unix))]
fn thread_us() -> Result<f64> {
    Err("Requires a POSIX thread CPU clock".into())
}

fn measure(mode: &str, dry: &Path) -> Result<()> {
    let mut s = Session::new(
        factory(4),
        Format {
            rate: RATE,
            size: SIZE,
        },
        0,
        vec![],
        vec![],
    );
    let mut driver = s.start_offline()?;
    let mut mix = Mixdown::default();
    let start = Instant::now();
    let faders = if mode == "render" {
        let tmp = mix.render(dry, dry.parent().unwrap(), false)?;
        s.listen_take(Track::load(&tmp.path().join("Mix.wav"), false)?, 0.)?;
        None
    } else {
        let (live, faders) = LiveMix::prepare(dry, &mix)?;
        s.listen_mix(live)?;
        Some(faders)
    };
    // Include initial paging in time-to-sound, then time exactly BLOCKS callbacks.
    loop {
        if driver
            .block(&[0.; SIZE])
            .as_flattened()
            .iter()
            .any(|x| x.abs() > 1e-6)
        {
            break;
        }
        if !s.is_playing() || start.elapsed().as_secs() > 5 {
            return Err("No preview signal".into());
        }
        std::thread::sleep(Duration::from_secs_f64(PERIOD));
    }
    let initial = s.playback_position();
    let setup = start.elapsed().as_secs_f64() * 1000.;
    let mut times = Vec::with_capacity(BLOCKS);
    let mut peak = 0f32;
    let mut max_cpu = 0f64;
    // Pair the worst wall time with CPU from that very callback. The two
    // maxima need not belong to the same block when the thread is preempted.
    let mut worst = (0f64, 0f64);
    let mut cpu_late = 0;
    let cpu = usage()?.0;
    let start = Instant::now();
    for block in 0..BLOCKS {
        if block % 8 == 0 {
            if let Some(f) = &faders {
                mix.levels[2] = 60 + (block % 80) as u16;
                mix.offset_ms = if block % 16 == 0 { 12. } else { -8. };
                f.update(&mix);
            }
        }
        let before = thread_us()?;
        let now = Instant::now();
        let audio = driver.block(&[0.; SIZE]);
        let elapsed = now.elapsed().as_secs_f64() * 1e6;
        let used = thread_us()? - before;
        times.push(elapsed);
        if elapsed > worst.0 {
            worst = (elapsed, used);
        }
        max_cpu = max_cpu.max(used);
        cpu_late += usize::from(used > PERIOD * 1e6);
        for v in audio.as_flattened() {
            assert!(v.is_finite());
            peak = peak.max(v.abs());
        }
        let target = Duration::from_secs_f64(PERIOD * (block + 1) as f64);
        std::thread::sleep(target.saturating_sub(start.elapsed()));
    }
    let wall = start.elapsed().as_secs_f64();
    let (end, rss) = usage()?;
    times.sort_unstable_by(f64::total_cmp);
    let p99 = times[BLOCKS * 99 / 100];
    let late = times.iter().filter(|&&v| v > PERIOD * 1e6).count();
    println!(
        "{mode:>9}  {setup:8.2}  {:6.2}  {rss:8.2}  {p99:8.2}  {:8.2}  {max_cpu:10.2}  {:11.2}  {late:4} {cpu_late:4} / {BLOCKS}",
        (end - cpu) / wall * 100.,
        worst.0, worst.1
    );
    if !s.is_playing()
        || peak == 0.
        || (s.playback_position() - initial - BLOCKS as f32 * PERIOD as f32).abs() > 0.001
        || p99 > PERIOD * 1e6
    {
        return Err(format!(
            "Playback failed: position {} to {}, peak {peak}, p99 {p99}",
            initial,
            s.playback_position()
        )
        .into());
    }
    Ok(())
}

fn main() -> Result<()> {
    let args: Vec<_> = std::env::args_os().collect();
    if let [_, mode, path] = args.as_slice() {
        return measure(&mode.to_string_lossy(), Path::new(path));
    }
    println!(
        "     mode  ready_ms  CPU_%  peak_MiB    p99_us    max_us  max_cpu_us  cpu_at_max  wall  cpu / total"
    );
    for seconds in [30, 180] {
        let tmp = tempfile::tempdir()?;
        for (channels, file) in [(1, "1-dry.wav"), (2, "1-wet.wav"), (3, "1-dry.rlback")] {
            let spec = hound::WavSpec {
                channels,
                sample_rate: RATE,
                bits_per_sample: 32,
                sample_format: hound::SampleFormat::Float,
            };
            let mut wav = hound::WavWriter::create(tmp.path().join(file), spec)?;
            for n in 0..RATE * seconds {
                for _ in 0..channels {
                    wav.write_sample(if n % 200 < 100 { 0.05f32 } else { -0.05 })?
                }
            }
            wav.finalize()?;
        }
        for mode in if seconds == 30 {
            &["render", "live-30s"][..]
        } else {
            &["live-180s"][..]
        } {
            let status = Command::new(std::env::current_exe()?)
                .arg(mode)
                .arg(tmp.path().join("1-dry.wav"))
                .status()?;
            if !status.success() {
                return Err("Mix regression check failed".into());
            }
        }
    }
    Ok(())
}
