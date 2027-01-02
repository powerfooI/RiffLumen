//! Restore complete take sets, including recordings archived before 0.3.1.
use super::*;
use rifflumen::practice::record::recovery;

fn folder_key(dry: &Path) -> Result<&str> {
    dry.parent()
        .and_then(Path::file_name)
        .and_then(|n| n.to_str())
        .filter(|n| n.starts_with("Take-"))
        .ok_or_else(|| "Invalid trash entry".into())
}
fn scan(home: &Path) -> Result<Vec<PathBuf>> {
    let root = home.join("Removed");
    let mut removed = Vec::new();
    if !root.try_exists()? {
        return Ok(removed);
    }
    if root.symlink_metadata()?.is_symlink() {
        return Err("Invalid trash directory".into());
    }
    for dir in fs::read_dir(root)? {
        let dir = dir?;
        if !dir.file_type()?.is_dir() || !dir.file_name().to_string_lossy().starts_with("Take-") {
            continue;
        }
        for file in fs::read_dir(dir.path())? {
            let file = file?;
            let path = file.path();
            if file.file_type()?.is_file() && key(&path).is_ok() && wet_path(&path)?.is_file() {
                removed.push(path);
            }
        }
    }
    removed.sort_by(|a, b| b.file_name().cmp(&a.file_name()));
    Ok(removed)
}

// Stage hard links on the same volume. No destination is ever overwritten,
// and no source is unlinked until all parts and metadata are committed.
pub(super) fn transfer(dry: &Path, to: &Path, commit: impl FnOnce() -> Result<()>) -> Result<()> {
    if !to.symlink_metadata()?.is_dir()
        || !dry
            .parent()
            .ok_or("Invalid take")?
            .symlink_metadata()?
            .is_dir()
        || dry.with_extension("recording").try_exists()?
        || to
            .join(dry.file_name().unwrap())
            .with_extension("recording")
            .try_exists()?
    {
        return Err("Invalid or unfinished recording".into());
    }
    let mut files = vec![dry.to_owned(), wet_path(dry)?];
    let layers = dry.with_extension("rlback");
    if layers.try_exists()? {
        files.push(layers)
    } else if to
        .join(layers.file_name().unwrap())
        .symlink_metadata()
        .is_ok()
    {
        return Err("Layers already exist".into());
    }
    let mut links = Vec::new();
    let result = (|| {
        for src in &files {
            if !src.symlink_metadata()?.is_file() {
                return Err("Invalid recording file".into());
            }
            let dest = to.join(src.file_name().unwrap());
            fs::hard_link(src, &dest)?;
            links.push(dest);
        }
        commit()
    })();
    if let Err(err) = result {
        for link in links {
            fs::remove_file(link)?
        }
        return Err(err);
    }
    for src in files {
        fs::remove_file(src)?
    }
    Ok(())
}
impl Hub {
    pub fn removed_title(&self, dry: &Path) -> Option<&str> {
        let take = self.prefs.removed.get(folder_key(dry).ok()?)?;
        (!take.name.is_empty()).then_some(&take.name)
    }
}
impl Rig {
    pub(super) fn archive(&mut self, path: &Path) -> Result<()> {
        if path.parent() != Some(self.home.join("takes").as_path()) {
            return Err("Invalid take directory".into());
        }
        let id = key(path)?;
        let root = self.home.join("Removed");
        fs::create_dir_all(&root)?;
        if !root.symlink_metadata()?.is_dir() {
            return Err("Invalid trash directory".into());
        }
        let dir = tempfile::Builder::new()
            .prefix("Take-")
            .tempdir_in(root)?
            .keep();
        let folder = dir.file_name().unwrap().to_string_lossy().into_owned();
        let result = transfer(path, &dir, || {
            self.save_studio(|prefs| {
                if let Some(t) = prefs.takes.remove(&id) {
                    prefs.removed.insert(folder, t);
                }
            })
        });
        if result.is_err() {
            let _ = fs::remove_dir(dir);
        }
        result
    }
    pub(crate) fn offer_recording_recovery(&mut self) -> bool {
        if !self.studio_writable() || self.needs_recovery() {
            return false;
        }
        match recovery::interrupted(&self.home.join("takes")) {
            Ok(items) if !items.is_empty() => {
                self.hub.interrupted = items;
                self.set_page(Page::Hub(Panel::Recovery));
                self.hub.removed = scan(&self.home).unwrap_or_default();
                true
            }
            Err(e) => {
                self.message = self.language.describe(e.as_ref());
                false
            }
            _ => false,
        }
    }
    pub(super) fn open_recovery(&mut self) -> Result<()> {
        let home = self.home.clone();
        self.set_page(Page::Hub(Panel::Recovery));
        self.prepare(
            move |_| Ok((recovery::interrupted(&home.join("takes"))?, scan(&home)?)),
            |r, (interrupted, removed)| {
                r.hub.interrupted = interrupted;
                r.hub.removed = removed;
                Ok(())
            },
        )
    }
    fn recovered(&mut self) {
        self.message = self
            .text(
                "Available in Practice under Recordings",
                "可在练习室的录音列表中查看",
            )
            .into();
    }
    pub(super) fn restore_take(&mut self, i: usize) -> Result<()> {
        self.writable_studio()?;
        if self.recording() || self.loading() {
            return Err("Audio busy".into());
        }
        let dry = self.hub.removed.get(i).ok_or("Unknown recording")?.clone();
        let folder = folder_key(&dry)?;
        let root = self.home.join("Removed");
        if !root.symlink_metadata()?.is_dir() || dry.parent() != Some(root.join(folder).as_path()) {
            return Err("Invalid trash directory".into());
        }
        let id = key(&dry)?;
        let to = self.home.join("takes");
        if self.hub.prefs.takes.contains_key(&id) {
            return Err(self
                .text("Recording already exists", "同名录音已存在")
                .into());
        }
        transfer(&dry, &to, || {
            self.save_studio(|prefs| {
                if let Some(t) = prefs.removed.remove(folder) {
                    prefs.takes.insert(id, t);
                }
            })
        })?;
        self.hub.removed.remove(i);
        let _ = fs::remove_dir(root.join(folder));
        self.recovered();
        Ok(())
    }
    pub(super) fn repair(&mut self, i: usize) -> Result<()> {
        self.writable_studio()?;
        if self.recording() || self.loading() {
            return Err("Audio busy".into());
        }
        let marker = self
            .hub
            .interrupted
            .get(i)
            .ok_or("Unknown recording")?
            .clone();
        let folder = self.home.join("takes");
        self.prepare(
            move |_| recovery::recover(&folder, &marker).map(|_| marker),
            |r, marker| {
                r.hub.interrupted.retain(|m| m != &marker);
                r.recovered();
                Ok(())
            },
        )
    }
}
