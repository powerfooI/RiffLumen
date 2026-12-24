//! Copy user-dropped backing files on the decoder worker. Publish only
//! decodable audio and never replace a different file with the same name.
use super::Source;
use crate::{library::Category, practice::Track, Result};
use std::{
    fs::{self, File},
    io::{self, BufRead, BufReader},
    path::{Path, PathBuf},
};

fn same_contents(a: &Path, b: &Path) -> io::Result<bool> {
    let (a, b) = (File::open(a)?, File::open(b)?);
    if a.metadata()?.len() != b.metadata()?.len() {
        return Ok(false);
    }
    let (mut a, mut b) = (BufReader::new(a), BufReader::new(b));
    loop {
        let (x, y) = (a.fill_buf()?, b.fill_buf()?);
        let len = x.len().min(y.len());
        if len == 0 {
            return Ok(x.is_empty() && y.is_empty());
        }
        if x[..len] != y[..len] {
            return Ok(false);
        }
        a.consume(len);
        b.consume(len);
    }
}

pub(super) fn backing(path: PathBuf, folder: &Path) -> Result<Source> {
    if !path.is_file() || !Category::Backing.accepts(&path) {
        return Err("Unsupported backing file".into());
    }
    let audio = Track::load(&path, false)?;
    if path.starts_with(folder) {
        return Ok(Source {
            path,
            reamp: false,
            audio,
        });
    }
    fs::create_dir_all(folder)?;
    let stem = path.file_stem().ok_or("Missing file name")?;
    let extension = path.extension().ok_or("Missing extension")?;
    let mut dest = folder.join(path.file_name().ok_or("Missing file name")?);
    let mut number = 1;
    let mut staged = None;
    loop {
        if !dest.try_exists()? {
            if staged.is_none() {
                let mut tmp = tempfile::NamedTempFile::new_in(folder)?;
                io::copy(&mut File::open(&path)?, &mut tmp)?;
                staged = Some(tmp);
            }
            match staged.take().unwrap().persist_noclobber(&dest) {
                Ok(_) => break,
                Err(e) if e.error.kind() == io::ErrorKind::AlreadyExists => staged = Some(e.file),
                Err(e) => return Err(e.error.into()),
            }
        }
        if dest.is_file() && same_contents(&path, &dest)? {
            break;
        }
        number += 1;
        let mut name = stem.to_owned();
        name.push(format!(" ({number})."));
        name.push(extension);
        dest = folder.join(name);
    }
    Ok(Source {
        path: dest,
        reamp: false,
        audio,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn imports_are_repeatable_preserve_collisions_and_reject_invalid_files() -> Result<()> {
        let root = tempfile::tempdir()?;
        let folder = root.path().join("tracks");
        fs::create_dir(&folder)?;
        let src = root.path().join("one.part.WAV");
        let old = folder.join("one.part.WAV");
        fs::write(&old, b"keep")?;
        fs::write(&src, b"not a WAV")?;
        assert!(backing(src.clone(), &folder).is_err());
        assert_eq!(fs::read_dir(&folder)?.count(), 1);
        let mut wav = hound::WavWriter::create(
            &src,
            hound::WavSpec {
                channels: 1,
                sample_rate: 48000,
                bits_per_sample: 16,
                sample_format: hound::SampleFormat::Int,
            },
        )?;
        for _ in 0..480 {
            wav.write_sample(0i16)?;
        }
        wav.finalize()?;
        let dest = folder.join("one.part (2).WAV");
        for input in [&src, &src, &dest] {
            let source = backing(input.to_owned(), &folder)?;
            assert_eq!(source.path, dest);
            assert!(!source.reamp);
        }
        assert_eq!(fs::read_dir(&folder)?.count(), 2);
        assert_eq!(fs::read(&src)?, fs::read(&dest)?);
        assert_eq!(fs::read(&old)?, b"keep");
        Ok(())
    }
}
