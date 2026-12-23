use super::*;
use rifflumen::cab_mix::Mix;
use std::{io::BufWriter, path::Path};
use tempfile::TempPath;

#[derive(Default)]
pub struct CabDraft {
    pub mix: Mix,
    pub selected: usize,
}

#[derive(Clone, Copy)]
pub enum CabCommand {
    Open,
    Close,
    Select(usize),
    Level(usize, i16),
    Pan(usize, i16),
    Delay(usize, i16),
    Invert(usize),
    Mute(usize),
    Solo(usize),
    Blend(i16),
    Align,
    Export,
}

pub(super) fn render(home: &Path, mix: &Mix, rate: u32) -> Result<TempPath> {
    let folder = home.join(Category::Cabinet.folder());
    std::fs::create_dir_all(&folder)?;
    let mut file = tempfile::Builder::new()
        .prefix("Mix-")
        .suffix(".wav")
        .tempfile_in(folder)?;
    {
        use std::io::Write;
        let mut out = BufWriter::new(&mut file);
        mix.write(&mut out, rate)?;
        out.flush()?;
    }
    file.as_file().sync_all()?;
    Ok(file.into_temp_path())
}

impl Rig {
    pub(super) fn select_asset(&mut self, path: PathBuf) {
        if let Some(d) = &mut self.cab {
            d.mix.mics[d.selected].file = Some(path.clone());
        }
        self.asset = Some(path);
    }
    pub(super) fn keep_mix(&mut self, file: TempPath) -> Result<()> {
        let d = self.cab.as_ref().ok_or("Cabinet editor closed")?;
        // A temporary directory may resolve through /private on macOS. Use the
        // same library spelling as the browser. Preset loads canonicalize paths.
        let path = self
            .home
            .join(Category::Cabinet.folder())
            .join(file.file_name().ok_or("No file")?);
        file.keep()?;
        self.shelf.cabinets.insert(0, (path.clone(), d.mix.clone()));
        self.shelf.cabinets.truncate(32);
        self.asset = Some(path);
        self.rescan()
    }
    pub(super) fn cab_command(&mut self, cmd: CabCommand) -> Result<()> {
        use CabCommand::*;
        if !matches!(self.page, Page::Asset(..)) || self.browser.kind() != Some(Kind::Ir) {
            return Ok(());
        }
        if matches!(cmd, Open) {
            let mut d = CabDraft::default();
            if let Some(path) = &self.asset {
                if let Some((_, mix)) = self.shelf.cabinets.iter().find(|(p, _)| {
                    p == path
                        || (p.file_name() == path.file_name()
                            && p.canonicalize().is_ok_and(|v| v == *path))
                }) {
                    d.mix = mix.clone();
                } else {
                    d.mix.mics[0].file = Some(path.clone());
                    d.selected = 1;
                }
            }
            self.cab = Some(d);
            return Ok(());
        }
        let Some(d) = &mut self.cab else {
            return Ok(());
        };
        let mix = &mut d.mix;
        match cmd {
            Open => (),
            Close => self.cab = None,
            Select(i) => d.selected = i,
            Level(i, v) => mix.mics[i].db = v,
            Pan(i, v) => mix.mics[i].pan = v,
            Delay(i, v) => mix.mics[i].delay = v,
            Invert(i) => mix.mics[i].invert ^= true,
            Mute(i) => mix.mics[i].mute ^= true,
            Solo(i) => mix.solo = if mix.solo == Some(i) { None } else { Some(i) },
            Align => mix.align ^= true,
            Blend(v) => mix.blend = v,
            Export => {
                let mix = mix.clone();
                let home = self.home.clone();
                return self.prepare(
                    move |f| render(&home, &mix, f.rate),
                    |r, file| {
                        r.message = format!(
                            "{}  ·  {}",
                            r.text("Saved to Cabinet IRs", "已导出到箱体 IR"),
                            file.file_name().unwrap_or_default().to_string_lossy()
                        );
                        r.keep_mix(file)
                    },
                );
            }
        }
        Ok(())
    }
}
