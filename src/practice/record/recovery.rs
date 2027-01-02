//! Crash recovery is restricted to sets explicitly marked by our recorder.
//! Rebuild only the length words of known WAV headers, never truncate audio.
use super::*;
use std::io::{Cursor, Read, Seek, SeekFrom, Write};

pub(super) struct Journal {
    path: PathBuf,
    _lock: File,
}
impl Journal {
    pub(super) fn begin(take: &Take, rate: u32, layers: bool) -> Result<Self> {
        let path = take.dry.with_extension("recording");
        let mut file = File::create_new(&path)?;
        let initialize = (|| -> Result<()> {
            file.try_lock()?;
            writeln!(file, "RL1 {rate} {}", if layers { 4 } else { 2 })?;
            file.sync_data()?;
            Ok(())
        })();
        if let Err(e) = initialize {
            let _ = fs::remove_file(&path);
            return Err(e);
        }
        Ok(Self { path, _lock: file })
    }
    pub(super) fn finish(self) -> Result<()> {
        fs::remove_file(&self.path)?;
        Ok(())
    }
}

fn stamp(path: &Path) -> Option<&str> {
    let id = path.file_name()?.to_str()?.strip_suffix("-dry.recording")?;
    (id.len() <= 20 && !id.is_empty() && id.bytes().all(|x| x.is_ascii_digit())).then_some(id)
}

/// Both members stay out of playback while the writer's marker exists.
pub fn pending(path: &Path) -> bool {
    let Some((id, "dry" | "wet")) = path
        .file_stem()
        .and_then(|v| v.to_str())
        .and_then(|v| v.rsplit_once('-'))
    else {
        return false;
    };
    path.with_file_name(format!("{id}-dry.recording")).exists()
}

pub fn interrupted(folder: &Path) -> Result<Vec<PathBuf>> {
    let mut items = vec![];
    if !folder.try_exists()? {
        return Ok(items);
    }
    if folder.symlink_metadata()?.is_symlink() {
        return Err("Invalid recording directory".into());
    }
    for item in fs::read_dir(folder)? {
        let item = item?;
        let path = item.path();
        if stamp(&path).is_none() || !item.file_type()?.is_file() {
            continue;
        }
        if let Ok(file) = File::open(&path) {
            if file.try_lock().is_ok() {
                items.push(path);
            }
        }
    }
    items.sort_unstable();
    items.reverse();
    Ok(items)
}

#[cfg(unix)]
fn single_link(file: &File) -> Result<bool> {
    use std::os::unix::fs::MetadataExt;
    Ok(file.metadata()?.nlink() == 1)
}

#[cfg(windows)]
fn single_link(file: &File) -> Result<bool> {
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::Storage::FileSystem::{
        GetFileInformationByHandle, BY_HANDLE_FILE_INFORMATION,
    };

    let mut info = BY_HANDLE_FILE_INFORMATION::default();
    // SAFETY: The handle stays open for the call and info is writable.
    if unsafe { GetFileInformationByHandle(file.as_raw_handle(), &mut info) } == 0 {
        return Err(std::io::Error::last_os_error().into());
    }
    Ok(info.nNumberOfLinks == 1)
}

struct Part {
    file: File,
    header: u64,
    stride: u64,
    frames: u64,
}
impl Part {
    fn inspect(path: &Path, rate: u32, channels: u16) -> Result<Self> {
        if !path.symlink_metadata()?.is_file() {
            return Err("Invalid recording member".into());
        }
        let mut file = File::options().read(true).write(true).open(path)?;
        #[cfg(any(unix, windows))]
        if !single_link(&file)? {
            return Err("Shared recording member".into());
        }
        let mut expected = Cursor::new(Vec::new());
        hound::WavWriter::new(&mut expected, float_spec(rate, channels))?.finalize()?;
        let expected = expected.into_inner();
        let mut actual = vec![0; expected.len()];
        file.read_exact(&mut actual)?;
        let size = actual.len();
        if actual[..4] != expected[..4] || actual[8..size - 4] != expected[8..size - 4] {
            return Err("Unexpected WAV header, original left intact".into());
        }
        let header = size as u64;
        let stride = u64::from(channels) * 4;
        let frames = file
            .metadata()?
            .len()
            .checked_sub(header)
            .ok_or("Short WAV file")?
            / stride;
        if frames == 0 || header + frames * stride > u32::MAX as u64 {
            return Err("No recoverable WAV frames".into());
        }
        Ok(Self {
            file,
            header,
            stride,
            frames,
        })
    }
    // inspect leaves the file at the first sample. Ignore any incomplete
    // tail beyond the common length, and validate all parts before repair.
    fn verify_samples(&mut self, frames: u64) -> Result<()> {
        let mut buffer = [0u8; 16384];
        let mut bytes = frames * self.stride;
        while bytes > 0 {
            let n = bytes.min(buffer.len() as u64) as usize;
            self.file.read_exact(&mut buffer[..n])?;
            for word in buffer[..n].as_chunks::<4>().0 {
                if !f32::from_le_bytes(*word).is_finite() {
                    return Err(crate::Diagnostic::DamagedRecording.into());
                }
            }
            bytes -= n as u64;
        }
        Ok(())
    }
    fn repair(mut self, frames: u64) -> Result<()> {
        let bytes = frames * self.stride;
        self.file.seek(SeekFrom::Start(4))?;
        self.file
            .write_all(&((self.header + bytes - 8) as u32).to_le_bytes())?;
        self.file.seek(SeekFrom::Start(self.header - 4))?;
        self.file.write_all(&(bytes as u32).to_le_bytes())?;
        self.file.sync_data()?;
        Ok(())
    }
}

/// Hold the writer's exclusive lease until all headers are committed. The
/// marker survives any I/O failure, making the operation safe to retry.
pub fn recover(folder: &Path, marker: &Path) -> Result<Take> {
    let id = stamp(marker).ok_or("Unrecognized recording")?;
    if marker.parent() != Some(folder)
        || folder.symlink_metadata()?.is_symlink()
        || !marker.symlink_metadata()?.is_file()
    {
        return Err("Invalid recording path".into());
    }
    let lease = File::open(marker)?;
    lease.try_lock().map_err(|_| "Recording still active")?;
    if lease.metadata()?.len() > 64 {
        return Err("Invalid marker".into());
    }
    let mut text = String::new();
    (&lease).read_to_string(&mut text)?;
    let fields: Vec<_> = text.split_whitespace().collect();
    let ["RL1", rate, count @ ("2" | "4")] = fields.as_slice() else {
        return Err("Unknown recording format".into());
    };
    let rate = rate.parse()?;
    if !(8000..=192000).contains(&rate) {
        return Err("Invalid sample rate".into());
    }
    let take = Take {
        dry: marker.with_extension("wav"),
        wet: folder.join(format!("{id}-wet.wav")),
    };
    let mut parts = vec![
        Part::inspect(&take.dry, rate, 1)?,
        Part::inspect(&take.wet, rate, 2)?,
    ];
    if *count == "4" {
        parts.push(Part::inspect(&take.dry.with_extension("rlback"), rate, 3)?);
    }
    let frames = parts.iter().map(|p| p.frames).min().unwrap();
    for part in &mut parts {
        part.verify_samples(frames)?;
    }
    for part in parts {
        part.repair(frames)?;
    }
    fs::remove_file(marker)?;
    Ok(take)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(any(unix, windows))]
    #[test]
    fn recovery_refuses_to_rewrite_a_shared_wav() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("1-dry.wav");
        let mut wav = writer(&path, 48000, 1)?;
        wav.write_sample(0.125_f32)?;
        wav.finalize()?;
        Part::inspect(&path, 48000, 1)?;
        fs::hard_link(&path, dir.path().join("shared.wav"))?;
        assert!(
            matches!(Part::inspect(&path, 48000, 1), Err(e) if e.to_string() == "Shared recording member")
        );
        Ok(())
    }

    #[test]
    fn abrupt_exit_leaves_a_recoverable_multitrack_checkpoint() -> Result<()> {
        const CHILD: &str = "RIFFLUMEN_RECOVERY_TEST_DIR";
        if let Some(folder) = std::env::var_os(CHILD) {
            let (mut rec, mut tx) = pair(48000);
            let take = rec.start_with_layers(Path::new(&folder), true)?;
            let frames = [[0.07; 2]; 128];
            for _ in 0..210 {
                tx.send(&frames, &frames, &frames, &frames)
            }
            // Wait until the first checkpoint reaches disk, then exit without
            // unwinding the recorder or completing the second checkpoint.
            let deadline = std::time::Instant::now() + Duration::from_secs(3);
            loop {
                if hound::WavReader::open(take.dry.with_extension("rlback"))
                    .is_ok_and(|r| r.duration() >= 24000)
                {
                    std::process::exit(0);
                }
                assert!(std::time::Instant::now() < deadline);
                thread::sleep(Duration::from_millis(5));
            }
        }
        let dir = tempfile::tempdir()?;
        let status=std::process::Command::new(std::env::current_exe()?)
            .args(["--exact","practice::record::recovery::tests::abrupt_exit_leaves_a_recoverable_multitrack_checkpoint"])
            .env(CHILD,dir.path()).status()?;
        assert!(status.success());
        let candidates = interrupted(dir.path())?;
        assert_eq!(candidates.len(), 1);
        let take = recover(dir.path(), &candidates[0])?;
        let mut dry = hound::WavReader::open(&take.dry)?;
        let n = dry.duration();
        assert!((24000..=26880).contains(&n));
        assert_eq!(dry.samples::<f32>().last().unwrap()?, 0.07);
        assert_eq!(hound::WavReader::open(&take.wet)?.duration(), n);
        assert_eq!(
            hound::WavReader::open(take.dry.with_extension("rlback"))?.duration(),
            n
        );
        Ok(())
    }
    #[test]
    fn active_and_invalid_takes_are_untouched_then_headers_recover_together() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let folder = tmp.path();
        let (mut rec, mut capture) = pair(48000);
        let t = rec.start_with_layers(folder, true)?;
        let marker = t.dry.with_extension("recording");
        assert!(interrupted(folder)?.is_empty());
        assert!(recover(folder, &marker).is_err());
        let frames = [[0.25; 2]; 1000];
        capture.send(&frames, &frames, &frames, &frames);
        rec.stop()?;
        assert!(!marker.exists());
        fs::write(&marker, "RL1 48000 4")?;
        let aux = t.dry.with_extension("rlback");
        let original = fs::read(&t.dry)?;
        let mut stale = original.clone();
        stale[4..8].fill(0);
        stale[original.len() - 4004..original.len() - 4000].fill(0);
        fs::write(&t.dry, &stale)?;
        let data = fs::read(&aux)?;
        fs::write(&aux, b"wrong")?;
        assert!(recover(folder, &marker).is_err());
        assert_eq!(fs::read(&t.dry)?, stale);
        let mut damaged = data.clone();
        damaged[data.len() - 4..].copy_from_slice(&f32::NAN.to_le_bytes());
        fs::write(&aux, &damaged)?;
        assert!(recover(folder, &marker).is_err());
        assert!(marker.exists());
        assert_eq!(fs::read(&t.dry)?, stale);
        assert_eq!(fs::read(&aux)?, damaged);
        fs::write(&aux, &data[..data.len() - 1])?;
        let path = interrupted(folder)?.pop().unwrap();
        recover(folder, &path)?;
        assert_eq!(
            fs::read(&t.dry)?[original.len() - 4000..],
            original[original.len() - 4000..]
        );
        for path in [&t.dry, &t.wet, &aux] {
            assert_eq!(hound::WavReader::open(path)?.duration(), 999);
        }
        assert!(!marker.exists());
        Ok(())
    }
}
