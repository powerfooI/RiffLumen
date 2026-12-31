//! Only data files created here become managed presets. Never unpack paths,
//! permissions or links supplied by an archive into the user's library.
use super::*;
use async_zip::base::read::mem::ZipFileReader;
use futures_lite::io::AsyncReadExt;
use std::{
    collections::HashSet,
    fs::{self, File},
    io::{Read, Write},
    path::Path,
};
use tempfile::TempDir;

const TOTAL: u64 = 16 * 1024 * 1024;
const FILE: u64 = 256 * 1024;
const INDEX: &str = ".rifflumen-pack";

fn bounded(path: &Path, limit: u64) -> Result<Vec<u8>> {
    if !path.symlink_metadata()?.is_file() {
        return Err("Expected a regular file".into());
    }
    let mut bytes = Vec::new();
    File::open(path)?.take(limit + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > limit {
        return Err("Pack file too large".into());
    }
    Ok(bytes)
}

fn component(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 240
        && s == s.trim()
        && !s.starts_with('.')
        && !s.contains(['/', '\\', ':'])
        && !s.chars().any(char::is_control)
}

// Check every library-owned directory before writing, including broken links.
fn directory(path: &Path, create: bool) -> Result<bool> {
    match path.symlink_metadata() {
        Ok(m) if m.is_dir() => Ok(true),
        Ok(_) => Err("Expected a pack directory, not a link or file".into()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            if create {
                fs::create_dir(path)?;
            }
            Ok(create)
        }
        Err(e) => Err(e.into()),
    }
}

fn installed(dir: &Path) -> Result<Option<Pack>> {
    if !directory(dir, false)? {
        return Ok(None);
    }
    let pack: Pack = serde_json::from_slice(&bounded(&dir.join(INDEX), FILE)?)?;
    if !component(&pack.name)
        || dir.file_name() != Some(pack.name.as_ref())
        || pack.tones.is_empty()
        || pack.tones.len() > 512
        || !pack.tones.keys().all(|s| component(s))
    {
        return Err("Invalid pack index".into());
    }
    Ok(Some(pack))
}

pub fn scan(home: &Path) -> Result<Vec<Pack>> {
    let base = library::packs_dir(home);
    if !directory(&home.join("presets"), false)? || !directory(&base, false)? {
        return Ok(Vec::new());
    }
    let mut packs = Vec::new();
    for entry in fs::read_dir(base)? {
        let entry = entry?;
        if entry.file_type()?.is_dir() {
            if let Ok(Some(pack)) = installed(&entry.path()) {
                packs.push(pack);
            }
        }
    }
    packs.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(packs)
}

pub struct Pending {
    pub pack: Pack,
    pub previous: Option<Pack>,
    staged: Option<TempDir>,
}

impl Pending {
    pub fn removal(pack: Pack) -> Self {
        Self {
            previous: Some(pack.clone()),
            pack,
            staged: None,
        }
    }
    pub fn removing(&self) -> bool {
        self.staged.is_none()
    }

    pub fn read(home: &Path, path: &Path) -> Result<Self> {
        let data = bounded(path, TOTAL)?;
        // The ZIP reader reserves space from a ZIP64 count before reading
        // entries. Small preset bundles never require a ZIP64 locator.
        if data.windows(4).any(|s| s == b"PK\x06\x07") {
            return Err("ZIP64 is not supported".into());
        }
        let staged = tempfile::Builder::new().prefix(".pack-").tempdir_in(home)?;
        let pack = futures_lite::future::block_on(decode(data, staged.path(), path))?;
        fs::write(staged.path().join(INDEX), serde_json::to_vec(&pack)?)?;
        let base = library::packs_dir(home);
        let previous = if directory(&home.join("presets"), false)? && directory(&base, false)? {
            installed(&base.join(&pack.name))?
        } else {
            None
        };
        Ok(Self {
            pack,
            previous,
            staged: Some(staged),
        })
    }

    pub fn commit(self, home: &Path) -> Result<()> {
        let base = library::packs_dir(home);
        directory(&home.join("presets"), true)?;
        directory(&base, true)?;
        let dest = base.join(&self.pack.name);
        if installed(&dest)? != self.previous {
            return Err("Pack changed. Refresh the library and try again.".into());
        }
        let mut backup = None;
        if self.previous.is_some() {
            let backups = home.join("Pack Backups");
            directory(&backups, true)?;
            let version = tempfile::Builder::new()
                .prefix("backup-")
                .tempdir_in(backups)?;
            let saved = version.path().join(&self.pack.name);
            // The backup must outlive this operation, even if installation fails.
            let _ = version.keep();
            fs::rename(&dest, &saved)?;
            backup = Some(saved);
        }
        if let Some(staged) = self.staged {
            if let Err(e) = fs::rename(staged.path(), &dest) {
                if let Some(saved) = backup {
                    fs::rename(saved, dest)?;
                }
                return Err(e.into());
            }
            let _ = staged.keep();
        }
        Ok(())
    }
}

async fn decode(data: Vec<u8>, dir: &Path, zip: &Path) -> Result<Pack> {
    let reader = ZipFileReader::new(data).await?;
    if reader.file().entries().len() > 1100 {
        return Err("Too many ZIP entries".into());
    }
    let mut total = 0;
    let mut names = HashSet::new();
    let mut folder = None;
    let mut tones = BTreeMap::new();
    for (i, entry) in reader.file().entries().iter().enumerate() {
        let path = entry.filename().as_str()?;
        let kind = entry.external_file_attribute() >> 16 & 0o170000;
        if !matches!(kind, 0 | 0o040000 | 0o100000) {
            return Err("Links and special files are not supported".into());
        }
        let mut parts = path.strip_suffix('/').unwrap_or(path).rsplit('/');
        let file = parts.next().unwrap();
        if file == ".DS_Store" || path.starts_with("__MACOSX/") {
            continue;
        }
        let parent = parts.next();
        if parts.next().is_some() || !component(file) || parent.is_some_and(|p| !component(p)) {
            return Err("Use a flat ZIP or a single preset folder".into());
        }
        if path.ends_with('/') {
            continue;
        }
        let lower = file.to_lowercase();
        let preset = lower.ends_with(".json");
        if !preset && !lower.ends_with(".txt") && !lower.ends_with(".md") {
            return Err(format!("Unsupported pack file: {file}").into());
        }
        if !names.insert(lower) {
            return Err(format!("Duplicate file: {file}").into());
        }
        total += entry.uncompressed_size().min(FILE + 1);
        if entry.uncompressed_size() > FILE || total > TOTAL {
            return Err("Pack exceeds size limit".into());
        }
        let mut src = reader.reader_without_entry(i).await?;
        let mut bytes = Vec::new();
        (&mut src).take(FILE + 1).read_to_end(&mut bytes).await?;
        if bytes.len() as u64 != entry.uncompressed_size() || src.compute_hash() != entry.crc32() {
            return Err(format!("Damaged file: {file}").into());
        }
        if preset {
            if *folder.get_or_insert(parent) != parent || tones.len() >= 512 {
                return Err("Use one folder with up to 512 presets".into());
            }
            let board: Preset =
                serde_json::from_slice(&bytes).map_err(|e| format!("{file}: {e}"))?;
            board.validate().map_err(|e| format!("{file}: {e}"))?;
            if board
                .pedals()
                .any(|p| p.file.is_some() || p.capture.is_some())
            {
                return Err(format!("Preset requires external assets: {file}").into());
            }
            tones.insert(file.into(), Tags::infer(&board));
        }
        // create_new also catches names that alias on this particular filesystem.
        File::create_new(dir.join(file))?.write_all(&bytes)?;
    }
    let name = folder
        .ok_or("No presets in ZIP")?
        .or_else(|| zip.file_stem()?.to_str())
        .filter(|s| component(s))
        .ok_or("Invalid pack name")?;
    Ok(Pack {
        name: name.into(),
        tones,
    })
}
