//! Preflight and periodic checks on the control/writer threads only.
use super::{Path, Result};

#[cfg(unix)]
fn available(folder: &Path) -> Result<u64> {
    let info = rustix::fs::statvfs(folder)?;
    Ok(info.f_bavail.saturating_mul(info.f_frsize))
}
#[cfg(not(unix))]
fn available(_: &Path) -> Result<u64> {
    // Rely on the journal and explicit write errors on other platforms.
    Ok(u64::MAX)
}

pub(in crate::practice) fn check(
    folder: &Path,
    rate: u32,
    layers: bool,
    frames: usize,
) -> Result<()> {
    budget(available(folder)?, rate, layers, frames as u64)
}

fn budget(free: u64, rate: u32, layers: bool, frames: u64) -> Result<()> {
    // Allow for another whole second (checks run every half-second), WAV
    // headers and a disk reserve. The largest individual file sets RIFF's limit.
    let second = u64::from(rate) * 4;
    if free < 8 * 1024 * 1024 + second * if layers { 6 } else { 3 } {
        return Err(crate::Diagnostic::LowDiskSpace.into());
    }
    let max_frames = (u64::from(u32::MAX) - 4096) / if layers { 12 } else { 8 };
    if frames + u64::from(rate) >= max_frames {
        return Err(crate::Diagnostic::RecordingLimit.into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn layers_count_toward_disk_and_file_limits() {
        let free = 9 * 1024 * 1024;
        assert!(budget(free, 48000, false, 0).is_ok());
        assert!(budget(free, 48000, true, 0).is_err());
        assert!(budget(u64::MAX, 48000, false, 400_000_000).is_ok());
        assert!(budget(u64::MAX, 48000, true, 400_000_000).is_err());
    }
}
