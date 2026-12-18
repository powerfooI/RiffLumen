use rifflumen::preset::Kind;
use rifflumen_ampero::{factory::decode_bank, Options, Reason, Routing};

// A short LZO1X stream using only literal runs and distance-one matches.
// Keep the tests entirely independent of proprietary data and tools.
fn literals(stream: &mut Vec<u8>, data: &[u8]) {
    stream.push(0);
    let n = data.len() - 19;
    stream.extend(std::iter::repeat_n(0, n / 255));
    stream.push((n % 255 + 1) as u8);
    stream.extend(data);
}

fn repeat_last(stream: &mut Vec<u8>, count: usize) {
    stream.push(32);
    let n = count - 34;
    stream.extend(std::iter::repeat_n(0, n / 255));
    stream.push((n % 255 + 1) as u8);
    stream.extend([0, 0]);
}

fn record() -> [u8; 1024] {
    let mut bytes = [0_u8; 8700];
    bytes[0] = 2;
    bytes[4..12].copy_from_slice(b"Test Rig");
    bytes[131..143].copy_from_slice(&std::array::from_fn::<_, 12, _>(|i| i as u8));
    bytes[160..216].fill(255);
    bytes[160..164].copy_from_slice(&0x07000004u32.to_le_bytes());
    bytes[184..188].copy_from_slice(&0x0b00001du32.to_le_bytes());
    for (offset, values) in [
        (216, [30., 50., 50., 45., 60., 1., 0.]),
        (816, [20., 8., 30., 60., 100., 50., 1.]),
    ] {
        for (i, value) in values.into_iter().enumerate() {
            bytes[offset + 4 * i..offset + 4 * i + 4].copy_from_slice(&f32::to_le_bytes(value));
        }
    }
    bytes[1616..7216].fill(255);
    bytes[7216] = 1;
    bytes[7222] = 1;
    bytes[7230..7244].fill(255);
    bytes[7236] = 0;
    bytes[7286] = 50;
    bytes[7288] = 50;
    bytes[7296] = 120;
    bytes[7298] = 90;
    bytes[7306..7308].fill(1);
    bytes[7314] = 5;
    bytes[7316] = 2;
    let mut stream = vec![];
    literals(&mut stream, &bytes[..260]);
    repeat_last(&mut stream, 816 - 260);
    literals(&mut stream, &bytes[816..850]);
    repeat_last(&mut stream, 1616 - 850);
    literals(&mut stream, &bytes[1616..1636]);
    repeat_last(&mut stream, 7216 - 1636);
    literals(&mut stream, &bytes[7216..7320]);
    repeat_last(&mut stream, 8700 - 7320);
    stream.extend([17, 0, 0]);
    let mut record = [0; 1024];
    record[4..8].copy_from_slice(&(stream.len() as u32).to_le_bytes());
    record[8..12].copy_from_slice(&crc32fast::hash(&stream).to_le_bytes());
    record[20..20 + stream.len()].copy_from_slice(&stream);
    record
}

fn firmware(corrupt: bool) -> Vec<u8> {
    let mut bank = record().repeat(99);
    if corrupt {
        bank[98 * 1024 + 20] ^= 1;
    }
    let mut file = vec![0; 124];
    file[..4].copy_from_slice(b"HTFW");
    file[12..18].copy_from_slice(b"MP-300");
    file[28..32].copy_from_slice(b"V\x02\x04\x01");
    for offset in [36, 100] {
        file[offset..offset + 4].copy_from_slice(&(bank.len() as u32).to_le_bytes());
    }
    literals(&mut file, &bank);
    file.extend([17, 0, 0]);
    let len = file.len() as u32;
    file[8..12].copy_from_slice(&len.to_le_bytes());
    file
}

#[test]
fn full_bank_and_sparse_scene_inheritance() {
    let rows = decode_bank(&firmware(false)).unwrap();
    assert_eq!(rows.len(), 99);
    let patch = &rows[98];
    assert_eq!(patch.name, "Test Rig");
    assert_eq!(patch.routing, Routing::Serial);
    assert_eq!(patch.scenes.len(), 2);
    for (number, time) in [(1, 375), (2, 500)] {
        let mut warnings = vec![];
        let preset = patch
            .to_preset(
                &Options {
                    scene: number,
                    ..Default::default()
                },
                &mut warnings,
            )
            .unwrap();
        assert!(warnings
            .iter()
            .all(|w| matches!(w.reason, Reason::Approximation | Reason::UnsupportedScene)));
        assert!(preset.lanes[0][0].enabled);
        assert_eq!(preset.lanes[0][0].kind, Kind::Stack);
        assert_eq!(preset.lanes[0][0].values[0], 30);
        let delay = &preset.lanes[2][0];
        assert_eq!(delay.enabled, number == 1);
        assert_eq!(delay.kind, Kind::StereoDelay);
        assert_eq!(delay.values[0], time);
        assert_eq!(delay.values[3], time * 3 / 5);
    }
}

#[test]
fn refuses_truncation_version_mismatch_bad_offset_and_bad_last_patch() {
    let bad = decode_bank(&firmware(true)).unwrap_err().to_string();
    assert!(bad.contains("A32-3") && bad.contains("CRC"), "{bad}");
    let file = firmware(false);
    for i in [0, 12, 28, 31, 96, 100, 124] {
        let mut invalid = file.clone();
        invalid[i] ^= 0x80;
        assert!(decode_bank(&invalid).is_err());
    }
    assert!(decode_bank(&file[..file.len() - 1]).is_err());
}

#[test]
fn split_mix_copies_prefix_and_places_pan_before_shared_effects() {
    let mut patch = decode_bank(&firmware(false)).unwrap().remove(0);
    patch.routing = Routing::SplitMix { split: 1, merge: 3 };
    let mixer = rifflumen_ampero::Mixer {
        levels: [100., 50.],
        pans: [-25., 25.],
        balance: Some(50.),
    };
    patch.mixer = Some(mixer);
    let p = patch.to_preset(&Options::default(), &mut vec![]).unwrap();
    assert_eq!(p.blend, 33);
    assert_eq!(p.lanes[0][0], p.lanes[1][0]);
    for (lane, pan) in [(0, -50), (1, 50)] {
        let effect = p.lanes[lane].last().unwrap();
        assert_eq!(effect.kind, Kind::Pan);
        assert_eq!(effect.values[0], pan);
    }
}
