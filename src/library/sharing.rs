//! Portable, inspectable preset directories. Assets are named by digest and
//! shared between imported presets. No archive extraction or network access.
use super::{atomic_write, initialize, read_manifest, save, Category};
use crate::{
    preset::{Kind, Preset},
    Result,
};
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::Read,
    path::{Path, PathBuf},
};

const MAX_BYTES: u64 = 64 * 1024 * 1024;

fn read_asset(path: &Path) -> Result<Vec<u8>> {
    let meta = fs::symlink_metadata(path)?;
    if !meta.is_file() || meta.len() > MAX_BYTES || meta.len() == 0 {
        return Err(format!("Expected a regular asset up to 64 MiB: {}", path.display()).into());
    }
    let mut bytes = Vec::with_capacity(meta.len() as usize);
    fs::File::open(path)?
        .take(MAX_BYTES + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() as u64 != meta.len() {
        return Err("Asset length changed while reading".into());
    }
    Ok(bytes)
}

fn extension(kind: Kind) -> &'static str {
    if kind == Kind::Nam {
        "nam"
    } else {
        "wav"
    }
}

fn store(path: &Path, data: &[u8]) -> Result<()> {
    if path.try_exists()? {
        if read_asset(path)? != data {
            return Err(format!("Conflicting asset: {}", path.display()).into());
        }
        return Ok(());
    }
    atomic_write(path, data, false)
}

/// Export to a new folder. The manifest is published last, after every asset.
pub fn pack(preset: &Preset, dir: &Path) -> Result<PathBuf> {
    preset.validate()?;
    let mut copy = preset.clone();
    fs::create_dir(dir)?;
    for pedal in copy.lanes.iter_mut().flatten() {
        let (Some(kind), Some(path)) = (pedal.asset_kind(), &mut pedal.file) else {
            continue;
        };
        let ext = extension(kind);
        if !path
            .extension()
            .is_some_and(|s| s.eq_ignore_ascii_case(ext))
        {
            return Err(format!("Expected a .{ext} asset").into());
        }
        let data = read_asset(path)?;
        let target = dir.join(format!("{:x}.{ext}", Sha256::digest(&data)));
        store(&target, &data)?;
        *path = target;
    }
    let manifest = dir.join("preset.json");
    save(&copy, &manifest, false)?;
    Ok(manifest)
}

/// Accept only flat digest filenames, never arbitrary references from a JSON
/// file. Store verified assets once, then publish a normal library preset.
pub fn import(dir: &Path, root: &Path) -> Result<PathBuf> {
    let manifest = dir.join("preset.json");
    if !fs::symlink_metadata(&manifest)?.is_file() {
        return Err("Expected a regular preset.json".into());
    }
    let mut preset = read_manifest(&manifest)?;
    let id = format!("{:x}", Sha256::digest(serde_json::to_vec(&preset)?));
    let name: String = preset
        .name
        .chars()
        .filter(|c| c.is_alphanumeric() || matches!(c, '-' | '_' | ' '))
        .take(36)
        .collect();
    let output = root
        .join("presets")
        .join(format!("{}-{}.json", name.trim(), &id[..12]));
    // Verify the full package before creating library entries. Keep at most
    // one asset in memory on this pass, even in a large parallel board.
    let mut verified = std::collections::BTreeMap::new();
    for pedal in preset.lanes.iter_mut().flatten() {
        let (Some(kind), Some(path)) = (pedal.asset_kind(), &mut pedal.file) else {
            continue;
        };
        let (folder, ext) = (
            if kind == Kind::Nam {
                Category::Model
            } else {
                Category::Cabinet
            },
            extension(kind),
        );
        let hash = path
            .file_stem()
            .and_then(|p| p.to_str())
            .ok_or("Invalid asset name")?;
        if hash.len() != 64
            || !hash.bytes().all(|c| c.is_ascii_hexdigit())
            || path.as_os_str() != std::ffi::OsStr::new(&format!("{hash}.{ext}"))
        {
            return Err("Expected a flat SHA-256 asset name".into());
        }
        let target = root.join(folder.folder()).join(&*path);
        if !verified.contains_key(&target) {
            let source = dir.join(&*path);
            let digest = Sha256::digest(read_asset(&source)?);
            if hash != format!("{digest:x}") {
                return Err(format!("Asset checksum mismatch: {}", path.display()).into());
            }
            verified.insert(target.clone(), (source, digest));
        }
        *path = target;
    }
    initialize(root)?;
    for (target, (source, digest)) in verified {
        let bytes = read_asset(&source)?;
        if Sha256::digest(&bytes) != digest {
            return Err("Asset changed during import".into());
        }
        store(&target, &bytes)?;
    }
    for path in preset
        .lanes
        .iter_mut()
        .flatten()
        .filter_map(|fx| fx.file.as_mut())
    {
        *path = path.canonicalize()?;
    }
    if !output.try_exists()? || super::load(&output)? != preset {
        save(&preset, &output, false)?;
    }
    Ok(output)
}
