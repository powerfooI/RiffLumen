//! Validate library imports and stage a file pedal before changing the session.
use super::*;
use rifflumen::{
    editor::{AssetTarget, Feedback},
    preset::Preset,
    session::PreparedTone,
    Rack,
};
use std::{fs, io, path::Path};

// The worker writes only a hidden temporary file. A cancelled import
// drops it, even if preparation had already finished when Esc was pressed.
pub(super) struct Import {
    file: Option<tempfile::NamedTempFile>,
    dest: PathBuf,
}

pub(super) fn import(
    home: &Path,
    category: Category,
    source: &Path,
    format: Format,
) -> Result<Import> {
    let (kind, ext) = match category {
        Category::Model => (Kind::Nam, "nam"),
        Category::Cabinet => (Kind::Ir, "wav"),
        _ => return Err("Expected a model or cabinet".into()),
    };
    if !source
        .extension()
        .is_some_and(|s| s.eq_ignore_ascii_case(ext))
        || !source.is_file()
    {
        return Err(format!("Choose a .{ext} file").into());
    }
    let folder = home.join(category.folder());
    fs::create_dir_all(&folder)?;
    let dest = folder.join(source.file_name().ok_or("Missing file name")?);
    let file = if dest.try_exists()? {
        if source.canonicalize()? != dest.canonicalize()? {
            return Err(rifflumen::Diagnostic::PresetNameTaken.into());
        }
        None
    } else {
        let mut temp = tempfile::NamedTempFile::new_in(folder)?;
        io::copy(&mut fs::File::open(source)?, &mut temp)?;
        temp.as_file().sync_all()?;
        Some(temp)
    };
    let mut test = Preset::empty("Import");
    rifflumen::editor::load_asset(
        &mut test,
        0,
        AssetTarget::Insert(0),
        kind,
        file.as_ref().map_or(source, |temp| temp.path()).to_owned(),
        format.rate,
    )?;
    Rack::prepare(&test, format)?;
    Ok(Import { file, dest })
}

impl Rig {
    pub(super) fn pick_asset(&mut self, kind: Kind, exact: Option<(Slot, bool)>) -> Result<()> {
        let category = match kind {
            Kind::Nam => Category::Model,
            Kind::Ir => Category::Cabinet,
            _ => return Err("Choose NAM or IR".into()),
        };
        let board = self.session.board();
        let (slot, replace) = exact.unwrap_or_else(|| {
            let lane = self.selected.map_or(0, |s| s.lane);
            let (target, expected) = AssetTarget::for_selection(board, self.selected);
            let target = if expected == kind {
                target
            } else {
                AssetTarget::Auto
            };
            match target.resolve(&board.lanes[lane], kind) {
                AssetTarget::Replace(index) => (Slot { lane, index }, true),
                AssetTarget::Insert(index) => (Slot { lane, index }, false),
                AssetTarget::Auto => unreachable!(),
            }
        });
        if self.browser.category != category {
            self.change_category(category, Tab::Local)?;
        }
        self.set_page(Page::Asset(slot, replace));
        self.asset = slot
            .pedal(self.session.board())
            .filter(|fx| replace && fx.kind == kind)
            .and_then(|fx| fx.file.clone());
        Ok(())
    }

    pub fn import_file(&mut self, path: PathBuf) -> Result<()> {
        if !matches!(self.page, Page::Asset(..)) || self.needs_recovery() {
            return Ok(());
        }
        let home = self.home.clone();
        let category = self.browser.category;
        self.prepare(
            move |format| import(&home, category, &path, format),
            |r, Import { file, dest }| {
                if let Some(file) = file {
                    file.persist_noclobber(&dest)?;
                }
                r.select_asset(dest);
                r.browser.query.clear();
                r.message = r
                    .text(
                        "Imported. Select Apply to use this file.",
                        "已导入，点击应用即可使用。",
                    )
                    .into();
                r.browse(Tab::Local)
            },
        )
    }

    pub(super) fn apply_asset(&mut self, preview: bool, asset: Option<PathBuf>) -> Result<()> {
        let Page::Asset(slot, replace) = self.page else {
            return Ok(());
        };
        let Some(kind) = self.browser.kind() else {
            return Ok(());
        };
        let cycling = self.audition.is_some();
        let matching = preview && kind == Kind::Nam && self.match_preview;
        let locks = self.session.locks();
        let mix = self.cab.as_ref().map(|d| d.mix.clone());
        if mix.is_none() && asset.is_none() {
            return Ok(());
        }
        let home = self.home.clone();
        if preview
            && replace
            && slot
                .pedal(self.session.board())
                .is_some_and(|fx| !fx.enabled)
        {
            return Err(self
                .text(
                    "Enable the target pedal to audition.",
                    "请先启用目标效果器再试听。",
                )
                .into());
        }
        if preview
            && (!self.session.is_monitoring() || self.session.bypassed() || self.session.muted())
        {
            return Err(self
                .text(
                    "Monitor with bypass and mute off to audition.",
                    "试听时请开启监听，关闭旁通和静音。",
                )
                .into());
        }
        let mut board = self.session.board().clone();
        let original = (preview && !cycling).then(|| board.clone());
        self.prepare(
            move |format| {
                let generated = mix
                    .as_ref()
                    .map(|m| cabinet::render(&home, m, format.rate))
                    .transpose()?;
                let path = generated
                    .as_ref()
                    .map(|p| p.to_path_buf())
                    .or(asset)
                    .ok_or("No file")?;
                let old = slot.pedal(&board).map(|p| p.enabled);
                let target = if replace {
                    AssetTarget::Replace(slot.index)
                } else {
                    AssetTarget::Insert(slot.index)
                };
                let feedback = Edit::LoadAsset {
                    lane: slot.lane,
                    target,
                    kind,
                    path: path.clone(),
                }
                .apply_to(&mut board, format.rate)?;
                if replace && old == Some(false) {
                    board.lanes[slot.lane][slot.index].enabled = false;
                }
                let trim = if matching {
                    rifflumen::practice::loudness::measure_with_locks(&board, format, None, locks)?
                        .map(|v| (-21. - v).clamp(-60., 0.))
                } else {
                    None
                };
                let next = PreparedTone::new(board, format)?;
                let previous = original.map(|b| PreparedTone::new(b, format)).transpose()?;
                Ok((next, previous, feedback, generated, path, trim))
            },
            move |r, (next, previous, feedback, generated, path, trim)| {
                if preview {
                    if !r.session.is_monitoring() || r.session.muted() || r.session.bypassed() {
                        return Ok(());
                    }
                    let gain = trim.unwrap_or(r.session.comparison().trim);
                    if let Some(original) = previous {
                        r.audition = Some(r.session.audition_at(original, next, gain)?);
                    } else if let Some(current) = &mut r.audition {
                        r.session.replace_audition(current, next, gain)?;
                    } else {
                        return Ok(());
                    }
                    if kind == Kind::Nam {
                        r.asset = Some(path);
                    }
                    r.preview_trim = trim;
                    r.preview_ir = generated;
                } else {
                    if let Some(file) = generated {
                        r.keep_mix(file)?;
                    }
                    r.session.apply_prepared(next)?;
                    r.applied_asset(slot);
                    if let Feedback::Loaded {
                        trim,
                        info: Some(info),
                        ..
                    } = feedback
                    {
                        r.message = format!(
                            "IR   |   {} Hz   |   {} taps   |   {trim:+} dB",
                            info.rate, info.taps
                        );
                    }
                }
                Ok(())
            },
        )
    }

    fn applied_asset(&mut self, slot: Slot) {
        if let Some(path) = &self.asset {
            self.shelf.visit(Entry::File(path.clone()));
        }
        self.selected = Some(slot);
        self.set_page(Page::Parameters);
        self.refilter();
    }

    pub(super) fn finish_audition(&mut self, keep: bool) -> Result<()> {
        self.preview_trim = None;
        if let Some(a) = self.audition.take() {
            if let Some(file) = self.preview_ir.take() {
                if keep {
                    if let Err(e) = self.keep_mix(file) {
                        self.session.finish_audition(a, false)?;
                        return Err(e);
                    }
                }
            }
            self.session.finish_audition(a, keep)?;
            if let (true, Page::Asset(slot, _)) = (keep, self.page) {
                self.applied_asset(slot);
            }
        }
        Ok(())
    }
}
