use super::*;
use async_zip::{base::write::ZipFileWriter, Compression, ZipEntryBuilder};
use rifflumen::{preset::Preset, session::Program};
use std::fs;
use PackCommand as Pack;
use PreviewCommand as P;

fn zip(path: &Path, files: &[(&str, &[u8])]) -> Result<()> {
    futures_lite::future::block_on(async {
        let mut z = ZipFileWriter::new(Vec::<u8>::new());
        for (name, data) in files {
            let opts = ZipEntryBuilder::new(name.to_string().into(), Compression::Deflate);
            z.write_entry_whole(opts, data).await?;
        }
        fs::write(path, z.close().await?)?;
        Ok(())
    })
}

fn finish_preview(r: &mut Rig) -> Result<()> {
    let start = Instant::now();
    while r.preview.preparing() {
        r.poll_library()?;
        assert!(start.elapsed().as_secs() < 15);
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    Ok(())
}

#[test]
fn install_filter_update_and_uninstall_preserve_midi_edits_and_copies() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let home = tmp.path();
    library::initialize(home)?;
    let local = home.join("presets/Z.json");
    library::save(&factory(7), &local, false)?;
    let number = (FACTORY.len() + library::PLUGIN_SLOTS) as u8;
    let unchanged = || -> Result<()> {
        assert_eq!(Program::load(home, number)?.unwrap().board, factory(7));
        assert!(Program::load(home, number + 1)?.is_none());
        Ok(())
    };
    let path = home.join("Vol 1.zip");
    let bass = Preset::empty("Bass Lead");
    let json = serde_json::to_vec(&bass)?;
    let clean = serde_json::to_vec(&Preset::empty("Acoustic"))?;
    zip(
        &path,
        &[
            ("Kit/Bass.json", &json),
            ("Kit/Wood.json", &clean),
            ("Kit/README.txt", b"Information"),
        ],
    )?;
    let mut r = open(home);
    r.act(Packs(Pack::Show))?;
    r.import_pack(path.clone())?;
    settle(&mut r)?;
    assert!(r.packs.pending.as_ref().unwrap().previous.is_none());
    assert!(!library::packs_dir(home).exists());
    r.act(Packs(Pack::Cancel))?;
    assert!(!library::packs_dir(home).exists());
    r.import_pack(path)?;
    settle(&mut r)?;
    r.act(Packs(Pack::Confirm))?;
    settle(&mut r)?;
    unchanged()?;
    assert_eq!(r.entries.len(), 2);
    r.act(Packs(Pack::Instrument(Some(Instrument::Bass))))?;
    assert_eq!(r.entries.len(), 1);
    r.act(Packs(Pack::Style(Some(Style::Clean))))?;
    assert!(r.entries.is_empty());
    r.act(Packs(Pack::Style(Some(Style::Lead))))?;
    assert_eq!(r.entries.len(), 1);
    r.filter("missing".into());
    assert!(r.entries.is_empty());
    r.filter(String::new());
    r.act(Star(0))?;
    r.act(Open(0))?;
    settle(&mut r)?;
    assert_eq!(r.session.board(), &bass);
    assert!(!r.editable_preset());
    assert!(r.overwrite().is_err());
    assert!(r.save_named("New", true).is_err());
    r.act(Gain(Global::Input, 7))?;
    let edited = r.session.board().clone();
    let history = r.session.history();
    let other = home.join("Vol 2.zip");
    zip(&other, &[("Kit/Bass.json", &clean)])?;
    r.act(Packs(Pack::Show))?;
    r.import_pack(other)?;
    settle(&mut r)?;
    assert_eq!(
        r.packs
            .pending
            .as_ref()
            .unwrap()
            .previous
            .as_ref()
            .unwrap()
            .tones
            .len(),
        2
    );
    r.act(Packs(Pack::Confirm))?;
    settle(&mut r)?;
    unchanged()?;
    assert_eq!(r.entries.len(), 1);
    assert_eq!(r.entries, r.shelf.favorites());
    assert_eq!(r.session.history(), history);
    assert_eq!(r.session.board(), &edited);
    let folder = library::packs_dir(home).join("Kit");
    assert_eq!(library::load(&folder.join("Bass.json"))?.name, "Acoustic");
    assert!(!folder.join("Wood.json").exists());
    r.act(Save)?;
    settle(&mut r)?;
    let Some(Entry::File(copy)) = r.entry() else {
        panic!("Missing personal copy")
    };
    assert!(r.editable_preset() && copy.exists());
    r.finish()?;
    drop(r);
    let mut r = open(home);
    r.act(Packs(Pack::Show))?;
    settle(&mut r)?;
    assert_eq!(r.packs.list.len(), 1);
    r.act(Packs(Pack::Remove(0)))?;
    r.act(Back)?;
    assert!(folder.exists());
    r.act(Packs(Pack::Remove(0)))?;
    r.act(Packs(Pack::Confirm))?;
    settle(&mut r)?;
    assert!(r.entries.is_empty() && r.packs.list.is_empty());
    assert!(local.exists() && copy.exists() && !folder.exists());
    assert_eq!(fs::read_dir(home.join("Pack Backups"))?.count(), 2);
    Ok(())
}

#[test]
fn reject_damaged_oversized_external_or_unsafe_packs_without_partial_install() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let home = tmp.path();
    let path = home.join("Unsafe.zip");
    let clean = serde_json::to_vec(&factory(2))?;
    let mut external = Preset::empty("IR");
    let mut ir = rifflumen::preset::Pedal::new(Kind::Ir);
    ir.file = Some("../private.wav".into());
    external.lanes[0].push(ir);
    let dangerous = serde_json::to_vec(&external)?;
    let big = vec![b' '; 256 * 1024 + 1];
    for (name, data) in [
        ("Kit/../outside.json", clean.as_slice()),
        ("/bad.json", &clean),
        ("Kit/a.JSON", &clean),
        ("Kit/b.json", b"{broken"),
        ("Kit/b.json", &dangerous),
        ("Kit/doc.md", &big),
        ("Kit/b.wav", &clean),
        ("Kit/..\\other.json", &clean),
    ] {
        zip(&path, &[("Kit/A.json", &clean), (name, data)])?;
        let mut r = open(home);
        r.act(Packs(Pack::Show))?;
        r.import_pack(path.clone())?;
        assert!(settle(&mut r).is_err(), "{name}");
        assert!(r.packs.pending.is_none());
        assert!(library::scan(home, library::Category::Preset)?.is_empty());
        assert!(!home.join("outside.json").exists());
        r.finish()?;
    }
    zip(&path, &[("A.json", &clean)])?;
    let mut data = fs::read(&path)?;
    let cd = data.windows(4).position(|s| s == b"PK\x01\x02").unwrap();
    data[cd + 16] ^= 1; // corrupt the central CRC without damaging the JSON
    fs::write(&path, data)?;
    let mut r = open(home);
    r.act(Packs(Pack::Show))?;
    r.import_pack(path.clone())?;
    assert!(settle(&mut r).is_err());
    assert!(r.packs.pending.is_none());
    zip(&path, &[("A.json", &clean)])?;
    r.import_pack(path)?;
    settle(&mut r)?;
    let unmanaged = library::packs_dir(home).join("Unsafe");
    fs::create_dir_all(&unmanaged)?;
    fs::write(unmanaged.join("note"), b"keep")?;
    assert!(r.act(Packs(Pack::Confirm)).is_err());
    assert_eq!(fs::read(unmanaged.join("note"))?, b"keep");
    Ok(())
}

#[test]
fn comparison_coalesces_selection_and_never_recalls_or_saves() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let mut r = open(tmp.path());
    r.act(Gain(Global::Input, 6))?;
    let edits = r.session.board().clone();
    let history = r.session.history();
    r.act(Preview(P::Inspect(1)))?;
    r.act(Preview(P::Inspect(2)))?;
    r.act(Preview(P::Inspect(3)))?;
    finish_preview(&mut r)?;
    let ready = r.preview.ready.as_ref().unwrap();
    assert_eq!(ready.b, factory(3));
    assert_eq!(ready.audio.count(), 2);
    assert!(ready.audio.lufs() <= -21.);
    assert!(!ready.take && !r.preview.playing());
    r.act(Preview(P::Switch))?;
    assert!(r.preview.side_a);
    r.act(Preview(P::Pin))?;
    r.act(Preview(P::Inspect(0)))?;
    finish_preview(&mut r)?;
    let ready = r.preview.ready.as_ref().unwrap();
    assert_eq!(ready.a, factory(3).name);
    assert_eq!(ready.b, factory(0));
    r.act(Star(0))?;
    assert_eq!(r.shelf.favorites(), &[Entry::Factory(0)]);
    // No device in this session. The user can still review the rendered pair.
    assert!(r.act(Preview(P::Toggle)).is_err());
    r.act(Preview(P::Inspect(6)))?;
    r.act(Back)?;
    finish_preview(&mut r)?;
    assert!(!r.preview.playing() && r.preview.entry.is_none() && r.preview.ready.is_none());
    assert_eq!(r.session.history(), history);
    assert_eq!(r.session.board(), &edits);
    assert!(r.shelf.recent().is_empty());
    Ok(())
}
