//! Offline, one-way conversion of Ampero II Stomp editor presets.
//! Vendor data stays in the report. Only native objects reach the player.
mod decode;
pub mod factory;
mod mapping;
mod voices;

pub use decode::{decode, Block, Mixer, Patch, Routing, Scene};
pub use mapping::{Reason, Warning};
use rifflumen::{
    library,
    preset::{Kind, Preset},
    Result,
};
use serde::Serialize;
use std::{
    fs::{self, File},
    io::{Read, Write},
    path::{Path, PathBuf},
};

pub struct Asset {
    pub slot: String,
    pub kind: Kind,
    pub path: PathBuf,
}

pub struct Options {
    pub scene: u8,
    pub assets: Vec<Asset>,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            scene: 1,
            assets: Vec::new(),
        }
    }
}

#[derive(Debug, Serialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    Success,
    Partial,
    Failure,
}

#[derive(Debug, Serialize)]
pub struct Report {
    pub source: PathBuf,
    pub scene: u8,
    pub status: Status,
    pub output: Option<PathBuf>,
    pub error: Option<String>,
    pub warnings: Vec<Warning>,
    pub patch: Option<Patch>,
}

impl Patch {
    /// Map a decoded scene in memory. Warnings survive a failed mapping,
    /// including a scene where every block is unsupported.
    pub fn to_preset(&self, options: &Options, warnings: &mut Vec<Warning>) -> Result<Preset> {
        mapping::map(self, options, warnings)
    }
}

fn is_export(path: &Path) -> bool {
    path.extension()
        .is_some_and(|s| s.eq_ignore_ascii_case("prst"))
}

fn write_preset(report: &mut Report, options: &Options, out: &Path, stem: &str) -> Result<()> {
    let mut bytes = Vec::new();
    File::open(&report.source)?
        .take(decode::MAX_FILE as u64 + 1)
        .read_to_end(&mut bytes)?;
    let patch = report.patch.insert(decode(&bytes)?);
    let preset = patch.to_preset(options, &mut report.warnings)?;
    let manifest = out.join(format!("{stem}.json"));
    let folder = out.join(stem);
    if manifest.try_exists()? || folder.try_exists()? {
        return Err(format!("Output already exists for {stem}").into());
    }
    report.output = Some(if preset.pedals().any(|p| p.file.is_some()) {
        library::sharing::pack(&preset, &folder)?
    } else {
        library::save(&preset, &manifest, false)?;
        manifest
    });
    report.status = if report
        .warnings
        .iter()
        .all(|w| w.reason == Reason::Approximation)
    {
        Status::Success
    } else {
        Status::Partial
    };
    Ok(())
}

fn convert_one(source: PathBuf, options: &Options, out: &Path, reports: &Path) -> Result<Report> {
    let stem = source
        .file_stem()
        .and_then(|s| s.to_str())
        .filter(|s| !matches!(*s, "." | ".."))
        .ok_or("Invalid export filename")?
        .to_owned();
    let report_path = reports.join(format!("{stem}.json"));
    let mut file =
        File::create_new(&report_path).map_err(|e| format!("{}: {e}", report_path.display()))?;
    let mut report = Report {
        source,
        scene: options.scene,
        status: Status::Failure,
        output: None,
        error: None,
        warnings: Vec::new(),
        patch: None,
    };
    if let Err(e) = write_preset(&mut report, options, out, &stem) {
        report.error = Some(e.to_string());
    }
    serde_json::to_writer_pretty(&mut file, &report)?;
    file.write_all(b"\n")?;
    Ok(report)
}

/// Convert one file or the direct .prst children of a directory. A bad file
/// does not interrupt its siblings. Neither exports nor previous runs are replaced.
pub fn convert(input: &Path, out: &Path, options: &Options) -> Result<Vec<Report>> {
    let input = input.canonicalize()?;
    let (root, files) = if input.is_dir() {
        if !options.assets.is_empty() {
            return Err("Slot replacements require a single .prst file".into());
        }
        let mut files = Vec::new();
        for entry in fs::read_dir(&input)? {
            let entry = entry?;
            if entry.file_type()?.is_file() && is_export(&entry.path()) {
                files.push(entry.path());
            }
        }
        if files.is_empty() {
            return Err("No .prst files in input directory".into());
        }
        files.sort();
        (input, files)
    } else if input.is_file() && is_export(&input) {
        (input.parent().unwrap().to_owned(), vec![input])
    } else {
        return Err("Expected a .prst file or a directory".into());
    };
    fs::create_dir_all(out)?;
    let out = out.canonicalize()?;
    if out == root {
        return Err("Use a separate output directory".into());
    }
    let reports = out.join("reports");
    fs::create_dir_all(&reports)?;
    if !reports.symlink_metadata()?.is_dir() {
        return Err("Expected a regular reports directory".into());
    }
    Ok(files
        .into_iter()
        .map(|path| {
            convert_one(path.clone(), options, &out, &reports).unwrap_or_else(|e| Report {
                source: path,
                scene: options.scene,
                status: Status::Failure,
                error: Some(e.to_string()),
                warnings: Vec::new(),
                output: None,
                patch: None,
            })
        })
        .collect())
}
