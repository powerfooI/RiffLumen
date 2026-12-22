//! Process counters from Darwin. Sample outside the audio thread.
use super::*;
use std::{io, mem::MaybeUninit};

pub(super) struct Usage {
    pub at: Instant,
    pub cpu: Duration,
    pub footprint: u64,
    pub rss: u64,
    pub draws: usize,
}

pub(super) fn read() -> io::Result<Usage> {
    let mut times = MaybeUninit::<libc::rusage>::uninit();
    let mut memory = MaybeUninit::<libc::rusage_info_v0>::uninit();
    // SAFETY: both calls write into their matching SDK layout for this process.
    // The OS initializes each output on success and retains neither pointer.
    let (times, memory) = unsafe {
        if libc::getrusage(libc::RUSAGE_SELF, times.as_mut_ptr()) != 0
            || libc::proc_pid_rusage(
                libc::getpid(),
                libc::RUSAGE_INFO_V0,
                memory.as_mut_ptr().cast(),
            ) != 0
        {
            return Err(io::Error::last_os_error());
        }
        (times.assume_init(), memory.assume_init())
    };
    let duration = |t: libc::timeval| {
        Duration::from_secs(t.tv_sec as u64) + Duration::from_micros(t.tv_usec as u64)
    };
    Ok(Usage {
        at: Instant::now(),
        cpu: duration(times.ru_utime) + duration(times.ru_stime),
        footprint: memory.ri_phys_footprint,
        rss: memory.ri_resident_size,
        draws: METER_DRAWS.load(Ordering::Relaxed),
    })
}
