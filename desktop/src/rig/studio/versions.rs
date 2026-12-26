//! Versions share a stable original filename, even if the original is archived.
//! Existing recordings without snapshots remain playable and may be reamped.
use super::*;
use rifflumen::{dsp::locks::Locks, preset::Preset, session::PreparedTone};

#[derive(Clone, Serialize, Deserialize)]
pub struct Tone {
    pub board: Preset,
    pub locks: Locks,
}

impl Hub {
    pub fn selected_take(&self) -> Option<&Take> {
        self.take(self.selected.as_deref()?)
    }

    pub fn versions(&self) -> Vec<String> {
        let Ok(selected) = self.selected_key() else {
            return Vec::new();
        };
        let root = self
            .selected_take()
            .and_then(|t| t.root.as_ref())
            .unwrap_or(&selected);
        let mut ids: Vec<_> = self
            .prefs
            .takes
            .iter()
            .filter(|(id, t)| {
                t.root.as_ref().unwrap_or(id) == root
                    && Path::new(id).file_name() == Some(id.as_ref())
                    && id.ends_with("-dry.wav")
            })
            .map(|(id, _)| id.clone())
            .collect();
        if !ids.contains(&selected) {
            ids.push(selected.clone());
        }
        ids.sort_by_key(|id| id != root);
        ids
    }
}

impl Rig {
    pub(super) fn capture_tone(&self) -> Box<Tone> {
        Box::new(Tone {
            board: self.session.board().clone(),
            locks: self.session.locks(),
        })
    }

    pub fn note_take(&mut self, text: &str) -> Result<()> {
        let id = self.hub.selected_key()?;
        let text = text.trim();
        if text.chars().count() > 160 || text.chars().any(char::is_control) {
            return Err(self
                .text(
                    "Use up to 160 characters on one line.",
                    "备注限一行，最多 160 个字符。",
                )
                .into());
        }
        self.save_studio(|p| p.takes.entry(id).or_default().note = text.to_owned())
    }

    pub(super) fn open_version(&mut self, i: usize) -> Result<()> {
        let id = self
            .hub
            .versions()
            .into_iter()
            .nth(i)
            .ok_or("Version unavailable")?;
        let path = self.home.join("takes").join(id);
        let old = self.hub.selected.clone();
        self.select_take(path.clone())?;
        if old.as_ref() != Some(&path) {
            self.hub.compare = [old, Some(path)];
        }
        self.set_page(Page::Hub(Panel::Versions));
        Ok(())
    }

    pub(super) fn restore_tone(&mut self) -> Result<()> {
        if self.recording()
            || self.session.transport().decoding()
            || self.page != Page::Hub(Panel::Versions)
        {
            return Err("Finish recording or loading first".into());
        }
        let tone = self
            .hub
            .selected_take()
            .and_then(|t| t.tone.clone())
            .ok_or(self.text(
                "No saved rig for this recording.",
                "这条录音没有保存效果链。",
            ))?;
        let id = self.hub.selected_key()?;
        self.prepare(
            move |format| {
                tone.locks.validate()?;
                Ok((PreparedTone::new(tone.board, format)?, tone.locks))
            },
            move |r, (prepared, locks)| {
                if r.recording()
                    || r.page != Page::Hub(Panel::Versions)
                    || r.hub.selected_key()? != id
                {
                    return Ok(());
                }
                r.session.recall_instrument(prepared, None, locks)?;
                r.recall_entry(None);
                r.set_page(Page::Parameters);
                r.message = r
                    .text(
                        "Rig and global locks restored. Save a copy to keep edits.",
                        "已恢复效果链与全局锁定，可另存副本。",
                    )
                    .into();
                Ok(())
            },
        )
    }
}
