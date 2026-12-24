use super::{Overrides, Restored, Snapshot, FILE};
use crate::{
    audio::Endpoint,
    i18n::Language,
    library,
    preset::Preset,
    session::{absolute_assets, Selection, Session, Shelf, MASTER_LIMIT_DB},
    Diagnostic, Result,
};
use serde::{Deserialize, Serialize};
use std::{fs::File, io::Read, path::Path};

const LIMIT: u64 = 2 * 1024 * 1024;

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
    fn index(&self, devices: &[Endpoint]) -> Option<usize> {
        devices.iter().position(|d| d.id() == self.id)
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
    #[serde(default, skip_serializing_if = "Option::is_none")]
    source: Option<library::Entry>,
    shelf: Shelf,
    matching: bool,
    #[serde(default)]
    trails_off: bool,
    #[serde(default)]
    locks: crate::dsp::locks::Locks,
    #[serde(default)]
    format: Option<crate::Format>,
    compact: bool,
}

impl State {
    pub(super) fn capture(home: &Path, snapshot: Snapshot<'_>) -> Result<Self> {
        let ses = snapshot.session;
        let mut state = State {
            version: 1,
            language: snapshot.language.code().into(),
            gain_db: ses.master_db(),
            input: Route::remember(ses.inputs(), ses.input()),
            output: Route::remember(ses.outputs(), ses.output()),
            board: absolute_assets(ses.board().clone())?,
            saved: ses
                .dirty()
                .then(|| absolute_assets(ses.saved().clone()))
                .transpose()?,
            source: match ses.source() {
                Some(library::Entry::File(path)) => path
                    .strip_prefix(home)
                    .ok()
                    .map(|p| library::Entry::File(p.to_owned())),
                other => other.cloned(),
            },
            shelf: snapshot.shelf.clone(),
            matching: ses.comparison().enabled,
            trails_off: !ses.trails(),
            locks: ses.locks(),
            format: Some(ses.format()),
            compact: snapshot.compact,
        };
        state
            .shelf
            .files(|p| p.strip_prefix(home).unwrap_or(p).to_owned());
        Ok(state)
    }

    pub(super) fn read(
        home: &Path,
        file_name: &str,
        ses: &mut Session,
        explicit: Overrides,
    ) -> Result<Option<Restored>> {
        if ses.is_monitoring() {
            return Err("Stop monitoring before loading a session".into());
        }
        let file = match File::open(home.join(file_name)) {
            Ok(f) => f,
            Err(e) if file_name == FILE && e.kind() == std::io::ErrorKind::NotFound => {
                return Ok(None)
            }
            Err(e) => return Err(e.into()),
        };
        let mut data = Vec::new();
        file.take(LIMIT + 1).read_to_end(&mut data)?;
        if data.len() as u64 > LIMIT {
            return Err(Diagnostic::InvalidSession.into());
        }
        let mut state: State = serde_json::from_slice(&data)?;
        if state.version != 1 || !(-MASTER_LIMIT_DB..=MASTER_LIMIT_DB).contains(&state.gain_db) {
            return Err(Diagnostic::InvalidSession.into());
        }
        state.shelf.validate()?;
        state.locks.validate()?;
        let language = if explicit.language {
            None
        } else {
            Some(Language::parse(&state.language)?)
        };
        let mut format = state.format.unwrap_or(ses.format());
        if explicit.rate {
            format.rate = ses.format().rate;
        }
        if explicit.buffer {
            format.size = ses.format().size;
        }
        format.validate()?;
        // Validate every fallible part before replacing the current preferences.
        if !explicit.board {
            let saved = state.saved.unwrap_or_else(|| state.board.clone());
            let source = match state.source {
                Some(library::Entry::Factory(i)) if i < crate::preset::FACTORY.len() => {
                    Some(library::Entry::Factory(i))
                }
                Some(library::Entry::File(p))
                    if p.starts_with("presets")
                        && p.components()
                            .all(|c| matches!(c, std::path::Component::Normal(_)))
                        && p.extension()
                            .is_some_and(|ext| ext.eq_ignore_ascii_case("json")) =>
                {
                    Some(library::Entry::File(home.join(p)))
                }
                _ => None,
            };
            ses.resume_from(state.board, saved, source, format)?;
        } else if format != ses.format() {
            ses.apply_format(crate::session::PreparedTone::new(
                ses.board().clone(),
                format,
            )?)?;
        }
        ses.set_locks(state.locks)?;
        ses.set_matching(state.matching);
        ses.set_trails(!state.trails_off);
        state.shelf.files(|p| home.join(p));
        let input = state.input.map_or(ses.inputs().is_empty(), |r| {
            r.index(ses.inputs())
                .is_some_and(|i| ses.select_input(i, Some(r.channel)).is_ok())
        });
        let output = state.output.map_or(ses.outputs().is_empty(), |r| {
            r.index(ses.outputs())
                .is_some_and(|i| ses.select_output(i, Some(r.channel)).is_ok())
        });
        if !explicit.gain {
            ses.set_master_db(if input && output {
                state.gain_db
            } else {
                state.gain_db.min(0)
            });
        }
        Ok(Some(Restored {
            language,
            compact: state.compact,
            shelf: state.shelf,
            route_missing: !input || !output,
        }))
    }

    pub(super) fn write(&self, path: &Path) -> Result<()> {
        self.shelf.validate()?;
        let mut bytes = serde_json::to_vec_pretty(self)?;
        // A large collection of snapshots can exceed the limit just in indentation.
        if bytes.len() as u64 > LIMIT {
            bytes = serde_json::to_vec(self)?;
        }
        if bytes.len() as u64 > LIMIT {
            return Err(Diagnostic::InvalidSession.into());
        }
        library::atomic_write(path, &bytes, true)
    }
}
