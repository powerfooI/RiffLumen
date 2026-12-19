//! Per-library desktop preferences. Headless commands never open this file.
use super::{library, Language, Panel, Preset, Result, Settings};
use library::Entry;
use rifflumen::{
    audio::Endpoint,
    session::{Selection, MASTER_LIMIT_DB},
};
use serde::{Deserialize, Serialize};
use std::{fs::File, io::Read, path::Path};

const LIMIT: u64 = 2 * 1024 * 1024;
pub(super) const RECOVERY: &str = "recovery.json";
const FILE: &str = "session.json";

#[derive(Clone, Default, PartialEq, Serialize, Deserialize)]
pub(super) struct Shelf {
    pub favorites: Vec<Entry>,
    #[serde(default)]
    pub setlist: Vec<Preset>,
    recent: Vec<Entry>,
    #[serde(skip)]
    pub filter: usize,
}
impl Shelf {
    pub fn visit(&mut self, entry: Entry) {
        self.recent.retain(|e| e != &entry);
        self.recent.insert(0, entry);
        self.recent.truncate(20);
    }
    pub fn toggle(&mut self, entry: Entry) {
        if let Some(i) = self.favorites.iter().position(|e| e == &entry) {
            self.favorites.remove(i);
        } else {
            self.favorites.push(entry);
        }
    }
    pub fn section(&self) -> Option<&[Entry]> {
        match self.filter {
            1 => Some(&self.favorites),
            2 => Some(&self.recent),
            _ => None,
        }
    }
    fn files(&mut self, mut f: impl FnMut(&Path) -> std::path::PathBuf) {
        for e in self.favorites.iter_mut().chain(&mut self.recent) {
            if let Entry::File(path) = e {
                *path = f(path);
            }
        }
    }
}

#[derive(Serialize, Deserialize)]
struct Route {
    id: String,
    channel: usize,
}

impl Route {
    fn remember(devices: &[Endpoint], selection: &Selection) -> Option<Self> {
        let (index, channel) = selection.committed();
        Some(Self {
            id: devices.get(index)?.id(),
            channel,
        })
    }
    fn restore(&self, devices: &[Endpoint], selection: &mut Selection, stride: usize) -> bool {
        let Some(i) = devices.iter().position(|d| d.id() == self.id) else {
            return false;
        };
        if self.channel >= devices[i].channels.div_ceil(stride) {
            return false;
        }
        selection.select(i, self.channel, false);
        selection.channel = self.channel;
        true
    }
}

#[derive(Serialize, Deserialize)]
pub(super) struct State {
    version: u8,
    language: String,
    gain_db: i32,
    input: Option<Route>,
    output: Option<Route>,
    board: Preset,
    saved: Option<Preset>,
    shelf: Shelf,
    matching: bool,
    #[serde(default)]
    trails_off: bool,
    compact: bool,
}

pub(super) fn absolute_assets(mut board: Preset) -> Result<Preset> {
    for pedal in board.lanes.iter_mut().flatten() {
        if let Some(file) = &mut pedal.file {
            *file = std::path::absolute(&*file)?;
        }
    }
    Ok(board)
}

impl Panel {
    pub(super) fn remember(&self, s: &Settings) -> Result<()> {
        // A failed load may be recoverable on a later run (e.g. an offline IR drive).
        if self.tools.protect_session {
            return Ok(());
        }
        self.snapshot(s)?.write(&s.home.join(FILE), self.lang)
    }

    pub(super) fn snapshot(&self, s: &Settings) -> Result<State> {
        let ses = &self.session;
        let mut state = State {
            version: 1,
            language: match self.lang {
                Language::English => "en",
                Language::Chinese => "zh",
            }
            .into(),
            gain_db: ses.db,
            input: Route::remember(&ses.inputs, &ses.input),
            output: Route::remember(&ses.outputs, &ses.output),
            board: absolute_assets(ses.board().clone())?,
            saved: ses
                .dirty()
                .then(|| absolute_assets(ses.saved().clone()))
                .transpose()?,
            shelf: self.tools.shelf.clone(),
            matching: self.tools.compare.enabled,
            trails_off: !ses.trails,
            compact: self.deck.compact,
        };
        state
            .shelf
            .files(|p| p.strip_prefix(&s.home).unwrap_or(p).to_owned());
        Ok(state)
    }

    pub(super) fn restore(&mut self, s: &Settings) -> Result<()> {
        let result = self.read_session(s, FILE);
        self.tools.protect_session = result.is_err();
        if result.is_err() && !s.explicit.gain {
            self.session.db = self.session.db.min(0);
        }
        result
    }

    pub(super) fn read_session(&mut self, s: &Settings, file_name: &str) -> Result<()> {
        let file = match File::open(s.home.join(file_name)) {
            Ok(f) => f,
            Err(e) if file_name == FILE && e.kind() == std::io::ErrorKind::NotFound => {
                return Ok(())
            }
            Err(e) => return Err(e.into()),
        };
        let mut data = Vec::new();
        file.take(LIMIT + 1).read_to_end(&mut data)?;
        if data.len() as u64 > LIMIT {
            return Err(self.lang.session_invalid().into());
        }
        let mut state: State = serde_json::from_slice(&data)?;
        if state.version != 1 || !(-MASTER_LIMIT_DB..=MASTER_LIMIT_DB).contains(&state.gain_db) {
            return Err(self.lang.session_invalid().into());
        }
        if state.shelf.setlist.len() > super::stage::SONGS {
            return Err(self.lang.session_invalid().into());
        }
        for board in &state.shelf.setlist {
            board.validate()?;
        }
        let language = if s.explicit.language {
            self.lang
        } else {
            Language::parse(&state.language)?
        };
        // Validate every fallible part before replacing the current preferences.
        if !s.explicit.board {
            let saved = state.saved.unwrap_or_else(|| state.board.clone());
            self.session.resume(state.board, saved)?;
        }
        self.tools.song = 0;
        self.lang = language;
        self.deck.compact = state.compact;
        self.tools.compare.enabled = state.matching;
        self.session.trails = !state.trails_off;
        state.shelf.files(|p| s.home.join(p));
        self.tools.shelf = state.shelf;
        let ses = &mut self.session;
        let input = state.input.map_or(ses.inputs.is_empty(), |r| {
            r.restore(&ses.inputs, &mut ses.input, 1)
        });
        let output = state.output.map_or(ses.outputs.is_empty(), |r| {
            r.restore(&ses.outputs, &mut ses.output, 2)
        });
        if !s.explicit.gain {
            ses.db = if input && output {
                state.gain_db
            } else {
                state.gain_db.min(0)
            };
        }
        if !input || !output {
            self.message = self.lang.route_missing().into();
        }
        Ok(())
    }
}

impl State {
    pub(super) fn write(&self, path: &Path, lang: Language) -> Result<()> {
        let bytes = serde_json::to_vec_pretty(self)?;
        if bytes.len() as u64 > LIMIT {
            return Err(lang.session_invalid().into());
        }
        library::atomic_write(path, &bytes, true)
    }
}
