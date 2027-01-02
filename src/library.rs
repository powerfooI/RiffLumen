//! Local library. Presets use relative paths for assets next to the preset
//! or under the same library root, so a library can be moved as a directory.
use crate::{preset::Preset, Result};
use std::{
    env,
    fs::{self, File},
    io::{Read, Write},
    path::{Path, PathBuf},
};

pub mod model;
#[cfg(feature = "sharing")]
pub mod sharing;

pub const PLUGIN_SLOTS: usize = 4;

/// Optional banks share the preset browser but never occupy MIDI file numbers.
pub const PACKS_FOLDER: &str = ".rifflumen-packs";

pub fn packs_dir(root: &Path) -> PathBuf {
    root.join("presets").join(PACKS_FOLDER)
}

pub fn load(path: &Path) -> Result<Preset> {
    let path = path
        .canonicalize()
        .map_err(|e| format!("{}: {e}", path.display()))?;
    let mut preset = read_manifest(&path)?;
    for pedal in preset.lanes.iter_mut().flatten() {
        if let Some(file) = &mut pedal.file {
            let full = path.parent().unwrap_or(Path::new(".")).join(&*file);
            *file = full
                .canonicalize()
                .map_err(|e| format!("{}: {e}", full.display()))?;
        }
    }
    Ok(preset)
}

fn read_manifest(path: &Path) -> Result<Preset> {
    let file = File::open(path)?;
    let mut data = Vec::new();
    file.take(256 * 1024 + 1).read_to_end(&mut data)?;
    if data.len() > 256 * 1024 {
        return Err("Preset exceeds 256 KiB".into());
    }
    let preset: Preset = serde_json::from_slice(&data)?;
    preset.validate()?;
    Ok(preset)
}

pub fn save(preset: &Preset, path: &Path, replace: bool) -> Result<()> {
    preset.validate()?;
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."))
        .canonicalize()?;
    let mut preset = preset.clone();
    for pedal in preset.lanes.iter_mut().flatten() {
        if let Some(file) = &mut pedal.file {
            let full = file.canonicalize()?;
            *file = if let Ok(local) = full.strip_prefix(&parent) {
                local.to_owned()
            } else if let Some(sibling) = parent
                .parent()
                .and_then(|root| full.strip_prefix(root).ok())
                .filter(|_| parent.ends_with("presets") || parent.ends_with("plugin"))
            {
                Path::new("..").join(sibling)
            } else {
                full
            };
        }
    }
    let mut json = serde_json::to_vec_pretty(&preset)?;
    json.push(b'\n');
    atomic_write(path, &json, replace)
}

/// Commit a complete library file using a sibling temporary file.
pub fn atomic_write(path: &Path, data: &[u8], replace: bool) -> Result<()> {
    use std::sync::atomic::{AtomicU64, Ordering};
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let tmp = path.with_file_name(format!(
        ".rifflumen-{}-{}.tmp",
        std::process::id(),
        COUNTER.fetch_add(1, Ordering::Relaxed)
    ));
    let mut f = File::create_new(&tmp)?;
    let tmp = tempfile::TempPath::try_from_path(tmp)?;
    f.write_all(data)?;
    f.sync_all()?;
    drop(f);
    // On Windows this uses a non-replacing move even on volumes without
    // hard links. Keep the destination check and publication atomic.
    if replace {
        tmp.persist(path)
    } else {
        tmp.persist_noclobber(path)
    }
    .map_err(|e| e.error.into())
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Category {
    Preset,
    Model,
    Cabinet,
    Backing,
    Recording,
}
impl Category {
    pub const ALL: [Self; 5] = [
        Self::Preset,
        Self::Model,
        Self::Cabinet,
        Self::Backing,
        Self::Recording,
    ];
    pub fn folder(self) -> &'static str {
        match self {
            Self::Preset => "presets",
            Self::Model => "models",
            Self::Cabinet => "cabs",
            Self::Backing => "tracks",
            Self::Recording => "takes",
        }
    }
    pub fn accepts(self, file: &Path) -> bool {
        let ext = file
            .extension()
            .and_then(|v| v.to_str())
            .unwrap_or_default();
        #[cfg(feature = "media")]
        if self == Self::Backing
            && ["mp3", "flac", "ogg", "m4a", "aac"]
                .iter()
                .any(|e| ext.eq_ignore_ascii_case(e))
        {
            return true;
        }
        ext.eq_ignore_ascii_case(match self {
            Self::Preset => "json",
            Self::Model => "nam",
            _ => "wav",
        })
    }
}

/// Create storage only for interactive sessions. The headless DSP and plugin
/// can be used with read-only preset trees.
pub fn initialize(root: &Path) -> Result<()> {
    for folder in Category::ALL
        .map(Category::folder)
        .into_iter()
        .chain(["plugin"])
    {
        fs::create_dir_all(root.join(folder))?;
    }
    Ok(())
}

pub fn slot(root: &Path, n: usize) -> Result<Preset> {
    if !(1..=PLUGIN_SLOTS).contains(&n) {
        return Err("Invalid user slot".into());
    }
    let path = root.join("plugin").join(format!("{n}.json"));
    if !path.exists() {
        return Err(crate::Diagnostic::EmptySlot(n).into());
    }
    load(&path)
}

pub fn home() -> PathBuf {
    if let Some(path) = env::var_os("RIFFLUMEN_HOME") {
        return path.into();
    }
    if let Some(path) = env::var_os("XDG_DATA_HOME") {
        return PathBuf::from(path).join("rifflumen");
    }
    let legacy = env::var_os("HOME")
        .or_else(|| env::var_os("USERPROFILE"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."))
        .join(".local")
        .join("share")
        .join("rifflumen");
    #[cfg(windows)]
    if let Some(path) = env::var_os("LOCALAPPDATA") {
        let local = PathBuf::from(path).join("rifflumen");
        // Keep existing source builds on their original library.
        if local.is_dir() || !legacy.is_dir() {
            return local;
        }
    }
    legacy
}

pub fn scan(root: &Path, kind: Category) -> Result<Vec<PathBuf>> {
    fn walk(dir: &Path, kind: Category, depth: usize, files: &mut Vec<PathBuf>) -> Result<()> {
        for item in fs::read_dir(dir)? {
            let item = item?;
            let ty = item.file_type()?;
            let path = item.path();
            if ty.is_file() && kind.accepts(&path) {
                files.push(path);
            } else if ty.is_dir() && depth < 10 {
                walk(&path, kind, depth + 1, files)?;
            }
        }
        Ok(())
    }
    let mut files = vec![];
    let folder = root.join(kind.folder());
    if folder.is_dir() {
        walk(&folder, kind, 0, &mut files)?;
    }
    files.sort();
    Ok(files)
}

/// Files are ordered as in `scan`, followed by built-in rigs in the preset tab.
#[derive(Clone, Debug, Eq, PartialEq, Hash, serde::Serialize, serde::Deserialize)]
pub enum Entry {
    File(PathBuf),
    Factory(usize),
}

/// Cache lowercase relative paths once so live search never re-scans the disk.
#[derive(Default)]
pub struct Catalog {
    models: std::collections::HashMap<PathBuf, model::ModelInfo>,
    rows: Vec<(Entry, String)>,
    visible: Vec<usize>,
}

impl Catalog {
    pub fn open(root: &Path, category: Category) -> Result<Self> {
        let parent = root.join(category.folder());
        let mut rows = Vec::new();
        let mut models = std::collections::HashMap::new();
        for path in scan(root, category)? {
            let mut key = path.strip_prefix(&parent)?.to_string_lossy().to_lowercase();
            if category == Category::Model {
                if let Some(info) = model::ModelInfo::read(&path) {
                    key.push(' ');
                    key.push_str(&info.keywords().to_lowercase());
                    models.insert(path.clone(), info);
                }
            }
            rows.push((Entry::File(path), key));
        }
        if category == Category::Preset {
            for (i, name) in crate::preset::FACTORY.iter().enumerate() {
                rows.push((Entry::Factory(i), name.to_lowercase()));
            }
        }
        Ok(Self {
            models,
            visible: (0..rows.len()).collect(),
            rows,
        })
    }

    pub fn filter(&mut self, query: &str) {
        self.filter_collection(query, None);
    }

    /// A curated list can only select files that still exist in this index.
    /// Neither its ordering nor searching it affects MIDI program numbers.
    pub fn filter_collection(&mut self, query: &str, collection: Option<&[Entry]>) {
        self.filter_tagged(query, collection, |_| String::new());
    }
    pub fn model(&self, path: &Path) -> Option<&model::ModelInfo> {
        self.models.get(path)
    }
    pub fn filter_tagged(
        &mut self,
        query: &str,
        collection: Option<&[Entry]>,
        tags: impl Fn(&Entry) -> String,
    ) {
        let query = query.to_lowercase();
        let terms: Vec<_> = query.split_whitespace().collect();
        self.visible.clear();
        let rank = collection.map(|entries| {
            entries
                .iter()
                .enumerate()
                .map(|(i, entry)| (entry, i))
                .collect::<std::collections::HashMap<_, _>>()
        });
        self.visible.extend(
            self.rows
                .iter()
                .enumerate()
                .filter_map(|(index, (entry, key))| {
                    (rank.as_ref().is_none_or(|m| m.contains_key(entry))
                        && terms
                            .iter()
                            .all(|s| key.contains(s) || tags(entry).contains(s)))
                    .then_some(index)
                }),
        );
        if let Some(rank) = rank {
            self.visible.sort_by_key(|i| rank[&self.rows[*i].0]);
        }
    }

    pub fn len(&self) -> usize {
        self.visible.len()
    }
    pub fn is_empty(&self) -> bool {
        self.visible.is_empty()
    }
    pub fn get(&self, index: usize) -> Option<&Entry> {
        self.visible.get(index).map(|i| &self.rows[*i].0)
    }
}
