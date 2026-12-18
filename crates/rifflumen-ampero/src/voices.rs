//! Translations for the factory bank beyond the original eight STRIKE blocks.
//! Match specific catalog IDs. Unknown algorithms go to the normal diagnostics.
use crate::{Block, Reason, Warning};
use rifflumen::preset::{
    Kind::{self, *},
    Pedal,
};

const DIVISIONS: [f32; 11] = [
    4.,
    2.,
    3.,
    4. / 3.,
    1.,
    1.5,
    2. / 3.,
    0.5,
    0.75,
    1. / 3.,
    0.25,
];

struct Voice<'a> {
    slot: &'static str,
    tempo: u16,
    pedals: Vec<Pedal>,
    warnings: &'a mut Vec<Warning>,
}

impl Voice<'_> {
    fn add(&mut self, kind: Kind, values: &[f32]) {
        let mut pedal = Pedal::new(kind);
        for (i, &v) in values.iter().enumerate() {
            let spec = kind.parameters()[i];
            pedal.set(i, v.round() as i16);
            if v < f32::from(spec.min) || v > f32::from(spec.max) {
                self.warnings.push(Warning::new(
                    self.slot,
                    Reason::OutOfRange,
                    format!(
                        "{} {} limited from {v} to {}",
                        kind.name(),
                        spec.name,
                        pedal.values[i]
                    ),
                ));
            }
        }
        self.pedals.push(pedal);
    }
    fn trim(&mut self, level: f32) {
        if (level - 50.).abs() > 1. {
            self.add(Gain, &[db(level)]);
        }
    }
    fn synced_ms(&mut self, value: f32, sync: f32) -> f32 {
        if sync == 0. {
            return value;
        }
        let ix = value.round().clamp(0., 10.);
        if value != ix || self.tempo == 0 {
            self.warnings.push(Warning::new(
                self.slot,
                Reason::OutOfRange,
                "Invalid sync division or tempo",
            ));
        }
        60000. * DIVISIONS[ix as usize] / f32::from(self.tempo.max(1))
    }
    fn rate(&mut self, hz: f32, sync: f32) -> f32 {
        if sync == 0. {
            hz * 1000.
        } else {
            1_000_000. / self.synced_ms(hz, sync)
        }
    }
    fn bands(&mut self, freqs: &[f32], p: &[f32], scale: f32) {
        for (&hz, &level) in freqs.iter().zip(p) {
            if (level * scale).abs() >= 0.5 {
                self.add(Peak, &[hz, level * scale, 12.]);
            }
        }
        if self.pedals.is_empty() {
            self.add(Eq, &[0., 0., 0.]);
        }
    }

    fn head(&mut self, id: u32, p: &[f32; 25]) -> Option<()> {
        let [a, b, c, d, e, f, g, ..] = *p;
        // Normalize different control orders to gain, presence, master,
        // bass, middle, treble and the native circuit voicing.
        let settings = match id {
            0x01 | 0x29 => [a, b, c, 50., 50., b, 3.],
            0x04 | 0x0a | 0x0d => [a, 50. + f.min(1.) * 10., b, c, d, e, 1.],
            0x06 | 0x07 | 0x09 | 0x0e | 0x1c => [a, 50. + e.min(1.) * 10., b, c, 50., d, 1.],
            0x0c | 0x7f => [a, b, c, d, 50., e, 3.],
            0x10 | 0x27 => [a, 100. - b, c, d, 57., e, 2.],
            0x12 | 0x15 | 0x19 => [a, b, c, d, e, f, 1.],
            0x14 => [a, 50. + e * 10., 50., b, c, d, 7.],
            0x1a => [a, b, c, d, 50., e, 1.],
            0x20 | 0x2b | 0x2e | 0x31 => [a, b, c, d, e, f, 3.],
            0x2f => [(a + g) * 0.5, b, c, d, e, f, 3.],
            0x32 => [(a + b) * 0.5, c, d, e, f, g, 3.],
            0x3c | 0x42 | 0x48 | 0x4b | 0x4e | 0x58 => [a, b, c, d, e, f, 4.],
            0x4c => [b * 0.7 + a * 0.3, c, d, e, f, g, 3.],
            0x53 => [a, 50., b, c, d, e, 4.],
            0x61 | 0x62 => [b * 0.8 + a * 0.2, c, d, e, f, g, 5.],
            0x69 | 0x6a | 0x70 => [a, b, c, d, e, f, 5.],
            0x73 => [a, 50., f, b, c, e, 6.],
            0x74 => [a, 50., 50., b, 50., c, 6.],
            0x76 | 0x77 => [a, 50., b, c, d, e, 6.],
            _ => return None,
        };
        self.add(Stack, &settings);
        Some(())
    }

    fn cabinet(&mut self, id: u32, p: &[f32]) -> Option<()> {
        let style = match id {
            0x2b | 0x2c => 0.,
            0x05 | 0x08 | 0x2e | 0x32 | 0x35 => 1.,
            0x09 | 0x0a | 0x0c..=0x0e | 0x36 => 2.,
            0x0f | 0x10 | 0x3e..=0x40 => 3.,
            0x13 | 0x42 => 4.,
            0x1d | 0x1e | 0x4c => 5.,
            0x1b | 0x1c | 0x1f..=0x21 | 0x50 => 6.,
            0x17 if p[0] != 4. || p[1] != 0. => 7.,
            0x15 | 0x1a | 0x22 | 0x23 | 0x25 | 0x26 | 0x44 | 0x51 | 0x5a => 7.,
            0x5f | 0x60 => 8.,
            0x29 | 0x2a | 0x63 | 0x66 => 9.,
            _ => return None,
        };
        let mic = match p[0] as i32 {
            0..=2 => 0.,
            3 | 6 => 1.,
            4 | 5 | 7 => 2.,
            _ => 3.,
        };
        if style >= 8. {
            self.add(Speaker, &[p[1], p[4], p[5], style, mic, p[3] * 2.]);
        } else {
            self.add(Speaker, &[p[2], p[3], p[4], style, mic, p[1]]);
        }
        Some(())
    }

    fn delay(&mut self, id: u32, p: &[f32]) -> Option<()> {
        // Time, feedback, mix, right time, tone, modulation, mode and level.
        let (sync, ratio, tone, modulation, mode, level) = match id {
            0x1a | 0x1c => (4, 100., if id == 0x1a { 27. } else { 14. }, 4., 0., p[3]),
            0x1b | 0x1d => (6, p[3], if id == 0x1b { 27. } else { 14. }, 4., 0., p[5]),
            0x1e => (4, 100., 100., 0., 0., p[3]),
            0x1f | 0x23 => (6, p[3], 100., 0., if id == 0x23 { 1. } else { 0. }, p[5]),
            0x20 => (8, 100., 30. - p[4] * 0.2, p[3] * 0.4, 0., p[7]),
            0x21 => (10, p[3], 30. - p[6] * 0.2, p[5] * 0.4, 0., p[9]),
            0x28 => (4, 100., 80., 0., 2., p[3]),
            0x29 => (5, 100., p[4], p[3], 0., 50.),
            0x2a => (6, 100., p[5], p[4], 0., p[3]),
            0x2c => (9, 100., 65., p[4], 0., p[8]),
            0x2f | 0x30 => {
                let l = self.synced_ms(p[3], p[17]);
                let r = self.synced_ms(p[6], p[18]);
                self.add(StereoDelay, &[l, p[2], p[0], r, p[16], p[15], 3., p[1]]);
                return Some(());
            }
            _ => return None,
        };
        let ms = self.synced_ms(p[1], p[sync]);
        self.add(
            StereoDelay,
            &[
                ms,
                p[2].abs(),
                p[0],
                ms * ratio * 0.01,
                tone,
                modulation,
                mode,
                level,
            ],
        );
        Some(())
    }
}

fn db(v: f32) -> f32 {
    20. * (v.max(0.01) / 50.).log10()
}

pub(super) fn translate(
    block: &Block,
    tempo: u16,
    warnings: &mut Vec<Warning>,
) -> Option<Vec<Pedal>> {
    let mut v = Voice {
        slot: block.slot,
        tempo,
        pedals: Vec::new(),
        warnings,
    };
    let p = &block.parameters;
    let [a, b, c, d, e, f, g, h, i, ..] = *p;
    let id = block.id & 0x00ff_ffff;
    match (block.id >> 24, id) {
        (0, 0 | 1) => v.add(
            Compressor,
            &[
                -12. - a * 0.3,
                2. + a * 0.06,
                db(if id == 0 { b } else { c }) + 3.,
            ],
        ),
        (0, 3) => v.add(Compressor, &[-12. - a * 0.36, 1. + b * 0.08, db(c) + 3.]),
        (0, 0x0b | 0x0c) => {
            v.add(Gain, &[a * 0.15 + db(b)]);
            v.add(Eq, &[(c - 50.) * 0.2, 0., (d - 50.) * 0.2]);
        }
        (0, 0x0e | 0x14 | 0x15) => v.add(Gain, &[a * 0.16]),
        (0, 0x10) => v.add(Eq, &[-5., a * 0.05, a * 0.15]),
        (0, 0x13) => {
            v.add(CustomGate, &[b, 15., 40.]);
            v.add(Gain, &[a * 0.16]);
        }
        (0, 0x19) => {
            v.add(Eq, &[(a - 50.) * 0.2, 0., (b - 50.) * 0.2]);
            v.trim(c);
        }
        (0, 0x1a) => {
            v.add(Gain, &[a * 0.1 + b * 3.]);
            v.add(Tilt, &[50. + c * 15.]);
        }
        (0, 0x1b | 0x1c) => v.add(CustomGate, &[a, 5., if id == 0x1b { 45. } else { 20. }]),
        (1, 0) => v.add(Eq, &[a * 0.05, -a * 0.06, a * 0.08]),
        (1, 1) => {
            v.add(Eq, &[(a - 40.) * 0.16, -3. - d, (b - 35.) * 0.14]);
            v.trim(c);
        }
        (1, 3 | 6 | 7) => {
            v.add(Peak, &[b, a, c * 10.]);
            v.trim(d);
        }
        (1, 0x12) => {
            v.add(Sweep, &[a, c, d, 100. - e, 0.]);
            v.trim(f);
        }
        (1, 0x1b) => {
            let rate = v.rate(c, g);
            v.add(Sweep, &[0., d, e, 100., rate]);
        }
        (1, 0x27) => v.add(Pitch, &[a + (b - a) * c * 0.01, 100.]),
        (1, 0x2b) => {
            v.add(Pitch, &[a, 100.]);
            v.add(Chorus, &[350., b.abs(), 35.]);
            v.trim(c);
        }
        (1, 0x2d) => {
            v.add(Pitch, &[12., 32.]);
            v.add(Doubler, &[14., 35.]);
        }
        (1, 0x32) => v.add(Eq, &[-18., 6., -15.]),
        (1, 0x33) => v.add(Distortion, &[12. + a * 0.28, d, db(c) - 10.]),
        (1, 0x34) => v.add(Eq, &[2., -2., (b - 50.) * 0.16]),
        (1, 0x35 | 0x39 | 0x3a | 0x3c | 0x43) => {
            let hz: &[f32] = match id {
                0x35 => &[125., 400., 800., 1600., 4000.],
                0x39 => &[33., 150., 600., 2000., 8000.],
                0x3a => &[50., 120., 400., 800., 4500.],
                0x3c => &[80., 240., 750., 2200., 6600.],
                _ => &[
                    31., 63., 125., 250., 500., 1000., 2000., 4000., 8000., 16000.,
                ],
            };
            v.bands(hz, p, if id == 0x43 { 1. } else { 0.24 });
            if id != 0x3c {
                v.trim(p[hz.len()]);
            }
        }
        (1, 0x44) => v.add(Doubler, &[12. + a * 2., 45.]),
        (1, 0x46) => v.add(Voices, &[12., a, -12., c, 0., 0., f]),
        (1, 0x47) => v.add(
            Voices,
            &[
                -12.,
                a,
                -24.,
                b,
                0.,
                0.,
                100. * (a + b) / (a + b + c).max(1.),
            ],
        ),
        (1, 0x48) => v.add(Voices, &[a, e, p[10], p[14], p[15], p[19], p[21]]),
        (1, 0x4d) => v.add(
            Pitch,
            &[
                [
                    -12., -11., -9., -7., -5., -4., -2., 2., 4., 5., 7., 9., 11., 12.,
                ][(d as usize).min(13)],
                a,
            ],
        ),
        (1, 0x52) => {
            for band in p[..12].as_chunks::<3>().0 {
                v.add(Peak, &[band[0], band[2], band[1] * 10.]);
            }
            v.trim(p[14]);
        }
        (3, 1 | 6 | 8) => v.add(GreenDrive, &[a, b, c]),
        (3, 2 | 0x0b | 0x14 | 0x16 | 0x1e) => {
            let (tone, level) = match id {
                2 => (52., b),
                0x0b | 0x1e => (50. + (d - c) * 0.5, b),
                _ => (b, c),
            };
            v.add(Overdrive, &[4. + a * 0.32, tone, db(level) - 7.]);
        }
        (3, 0x22 | 0x24 | 0x26) => {
            let (tone, level) = if id == 0x22 { (b, c) } else { (45., b) };
            v.add(Distortion, &[20. + a * 0.4, tone, db(level) - 11.]);
        }
        (3, 0x3f | 0x40 | 0x44) => {
            let (tone, level) = if id == 0x3f {
                (b, c)
            } else {
                (if id == 0x44 { p[8] } else { e }, c)
            };
            v.add(Overdrive, &[6. + a * 0.26, tone, db(level) - 7.]);
        }
        (4, 0 | 1 | 8 | 0x11..=0x13 | 0x18 | 0x29) => {
            let rate = v.rate(
                b,
                if id == 0x29 {
                    g
                } else if (0x11..=0x13).contains(&id) {
                    e
                } else {
                    d
                },
            );
            let effect = match id {
                0x11..=0x13 => Flanger,
                0x29 => Tremolo,
                _ => Chorus,
            };
            v.add(effect, &[rate, a, if id == 0x18 { 100. } else { 45. }]);
        }
        (4, 2) => v.add(Chorus, &[420. + a * 210., 55., 42.]),
        (4, 0x0c | 0x15 | 0x1a | 0x1f | 0x21) => {
            let rate = v.rate(b, c);
            let effect = match id {
                0x15 | 0x21 => Tremolo,
                0x1a | 0x1f => Phaser,
                _ => Chorus,
            };
            v.add(effect, &[rate, a, 48.]);
        }
        (4, 0x0f) => {
            let rate = v.rate(b, g);
            v.add(Chorus, &[rate, (d + e + f) / 3., a]);
        }
        (4, 0x19) => {
            let rate = v.rate(a, b);
            v.add(Phaser, &[rate, 80., 50.]);
        }
        (4, 0x2a) => {
            let rate = v.rate(d, p[9]);
            v.add(Chorus, &[rate, e, a * 0.5]);
            v.add(Tremolo, &[rate, c * 0.45, g]);
        }
        (4, 0x2b | 0x2c) => {
            v.add(Doubler, &[4. + a * 0.19, 65.]);
            v.trim(e);
        }
        (4, 0x2d) => v.add(Swell, &[a, b * 50., -52.]),
        (5, 0..=4 | 7 | 8 | 10) => v.add(MagicWah, &[a, b, c, d]),
        (7, _) => v.head(id, p)?,
        (8, 0x76) => {
            v.add(
                Eq,
                &[
                    (c - 50.) * 0.16,
                    (d - 50.) * 0.16,
                    (e - 50.) * 0.16 + b * 3.,
                ],
            );
            v.trim(a);
        }
        (8, 0x7d) => {
            v.add(
                Peak,
                &[
                    if h == 0. {
                        60. + e * 6.
                    } else {
                        500. + e * 60.
                    },
                    g * 0.3, // The preamp uses a bipolar ±50 knob, unlike Para EQ's dB field.
                    4. + f * 0.4,
                ],
            );
            v.add(Eq, &[c * d * 0.001, -c * 0.03, i * 0.065]);
            v.trim(b);
        }
        (9, _) => v.cabinet(id, p)?,
        (10, 0x3c..=0x59) => {
            let style = match id {
                0x3c | 0x3d => 10.,
                0x3e => 11.,
                0x3f => 12.,
                0x40..=0x42 => 13.,
                0x43 => 14.,
                0x44 | 0x45 => 15.,
                0x46..=0x49 => 1.,
                0x4a | 0x4b => 3.,
                0x4c..=0x53 => 2.,
                0x57 | 0x58 => 5.,
                0x59 => 7.,
                _ => 6.,
            };
            let position = if (0x46..=0x51).contains(&id) && id % 2 == 1 {
                3.
            } else {
                0.
            };
            v.add(Speaker, &[b, f, g, style, 2., position]);
        }
        (11, 0x22) if (b, e, p[10], p[11]) != (4., 8., 1., 1.) => {
            let l = v.synced_ms(b, p[10]);
            let r = v.synced_ms(e, p[11]);
            v.add(StereoDelay, &[l, (c + f) * 0.5, a, r, 75., 0., 0., p[9]]);
        }
        (11, _) => v.delay(id, p)?,
        (12, 0x0b | 0x0c | 0x0e..=0x15) => {
            let size = match id {
                0x0b => 0.55,
                0x0c => 0.78,
                0x0e => 1.16,
                0x0f => 0.7,
                0x10 => 0.89,
                0x11 | 0x12 => 0.6,
                0x15 => 1.32,
                _ => 1.,
            };
            if matches!(id, 0x13 | 0x14) {
                v.add(Pitch, &[12., a * 0.45]);
            }
            // Change the decay taper without flattening the upper end.
            let decay = c * size / (1. + (size - 1.) * c.clamp(0., 100.) * 0.01);
            v.add(Concert, &[b, decay, a, d, e, f]);
        }
        _ => return None,
    }
    let names = v
        .pedals
        .iter()
        .map(|fx| fx.kind.name())
        .collect::<Vec<_>>()
        .join(" → ");
    v.warnings.push(Warning::new(
        block.slot,
        Reason::Approximation,
        format!(
            "{:#010x} → {names}. Native voicing and controls approximate the source",
            block.id
        ),
    ));
    Some(v.pedals)
}
