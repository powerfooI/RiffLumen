//! Muted duplex soak on an explicitly named USB interface. No session or recording writes.
fn main() -> rifflumen::Result<()> {
    use rifflumen::{
        audio::Endpoint,
        preset::factory,
        session::{Playback, Session},
        Format,
    };
    use std::time::{Duration, Instant};
    let minutes = std::env::var("RIFFLUMEN_SOAK_MINUTES")
        .ok()
        .map(|m| m.parse::<std::num::NonZeroU16>())
        .transpose()?
        .map_or(30, |m| u64::from(m.get()));
    let mut args = std::env::args().skip(1);
    let device = args
        .next()
        .ok_or("Specify the exact interface name and dry WAV")?;
    let dry = args.next().ok_or("Missing dry WAV")?;
    let mut boards = vec![factory(0), factory(4), factory(9)];
    for path in args {
        boards.push(rifflumen::library::load(std::path::Path::new(&path))?);
    }
    let mut s = Session::discover(
        factory(0),
        Format {
            rate: 48000,
            size: 128,
        },
        -60,
    )?;
    let find = |devices: &[Endpoint]| -> rifflumen::Result<usize> {
        let mut matches = devices.iter().enumerate().filter(|(_, e)| e.name == device);
        let (index, endpoint) = matches.next().ok_or("Interface not found")?;
        if matches.next().is_some() || endpoint.discovered_rate != 48000 {
            return Err("Ambiguous device or not at 48 kHz".into());
        }
        Ok(index)
    };
    s.select_input(find(s.inputs())?, None)?;
    s.select_output(find(s.outputs())?, Some(0))?;
    s.set_muted(true);
    s.load_track(dry.into(), true)?;
    while !s.poll_track()? {
        std::thread::sleep(Duration::from_millis(10));
    }
    if !s.transport().mix().repeat {
        s.toggle_repeat();
    }
    s.start()?;
    if !s.is_playing() {
        s.playback(Playback::Toggle)?;
    }
    let start = Instant::now();
    let mut last = None;
    for step in 0..=minutes * 6 {
        let deadline = start + Duration::from_secs(step * 10);
        while Instant::now() < deadline {
            s.poll()?;
            std::thread::sleep(Duration::from_millis(25));
        }
        let progress = s.stream_progress().ok_or("Stream stopped")?;
        if last.is_some_and(|(i, o)| i == progress.0 || o == progress.1) || !s.is_playing() {
            return Err("Stalled callback or playback".into());
        }
        last = Some(progress);
        println!(
            "{}s {} {:?} position {:.2}s {:?}",
            step * 10,
            s.board().name,
            progress,
            s.playback_position(),
            s.performance().unwrap()
        );
        if step > 0 && step % 3 == 0 && step < minutes * 6 {
            s.recall(boards[(step / 3) as usize % boards.len()].clone())?;
        }
    }
    let xruns = s.performance().unwrap().xruns;
    s.stop()?;
    if xruns != 0 {
        return Err("Check XRUNs in the log".into());
    }
    Ok(())
}
