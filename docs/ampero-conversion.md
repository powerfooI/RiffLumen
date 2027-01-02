# Ampero II Stomp presets

`rifflumen-ampero` reads local `.prst` files and writes ordinary editable RiffLumen presets. Conversion runs offline without an audio or MIDI device. After conversion, the player and WAV renderer need only the preset and any bundled assets. The converter never writes to the pedal.

## Factory bank

Use a local **Ampero II Stomp (MP-300) firmware 2.4.0 or 2.4.1** update file. The reader opens the file read-only, checks the model, version, lengths and per-patch CRCs, then decodes the preset section. It never runs the updater. Both versions contain the same 99 factory patch records.

```sh
cargo run --release --locked -p rifflumen-ampero -- factory \
  "Ampero II Stomp Firmware V2.4.1.bin" --install
cargo run --release --locked -p rifflumen
```

Press **L**, **/**, enter a number such as `A07-2` or a name such as `Dual Plexi`, then press **Enter** to recall it and **X** to edit it. The ten built-in presets and number shortcuts stay unchanged. Use a build containing the new effects to play these JSON files.

- The bank covers **A00-1 through A32-3**. A33-1 through A99-3 are empty user locations. A02-1 also has S2 and S3 files. Their sparse records inherit unset parameters and switches from the first scene. The two extra scenes produce identical audio with the available controls.
- `--install` selects the default RiffLumen library. Use `--out ./my-library` instead to prepare a separate collection. Pass `--home ./my-library` to the player to open it. Presets and reports are stored under `presets/Ampero II Stomp/` and `reports/Ampero II Stomp/`. A previous collection is never overwritten.
- The importer requires a mapping for every occupied slot before writing. The general calibration uses a synthetic plucked reference at 48 kHz to target −20 LUFS. It checks stronger plucks and lab signals to limit peak levels to −3 dBFS and caps output boost at 18 dB. The recognized stock A00-1 scene uses [STRIKE’s calibrated settings](ampero.md#strike-preset), including amp EQ, tempo, delay and reverb mixes, and both trims. Actual instrument levels will vary.

### Sound and coverage

The two banks use 206 distinct algorithm IDs across 848 occupied slots in the first scenes. The converter maps each ID to one or more editable native effects. Its reports preserve the source controls and switch states. The 72 serial and 27 layouts with a split and mixer were checked against both update files. A fixed 48 kHz dry take rendered through all 101 resulting files on macOS. Only A00-1 has been compared with the hardware over USB.

| Source family | Native interpretation and limits |
| --- | --- |
| Amps and preamps | Amp Stack uses eight voicings with different input gain, coupling, EQ and saturation. Related amp models share a voicing. Acoustic preamps use peaks and EQ. |
| Cabinets and instrument IRs | Speaker synthesizes 16 responses with mic and position controls. The bank is self-contained and contains no vendor impulses or model captures. |
| Gates, dynamics, drive and EQ | Gates, compressor, boosts, drives and cascaded parametric EQ bands. Native gain tapers, clipping and envelope times differ. Editing a compound block can require switching multiple pedals. |
| Modulation, pitch and filters | Chorus, flanger, tremolo, phaser, Auto Swell, Auto Filter and a three-voice Harmonizer. Harmony uses fixed intervals. Rotary, step patterns, detuning and octave tracking are approximations. |
| Delay and reverb | Stereo Delay supports independent tap lengths, ping-pong, reverse grains and four-tap patterns. Sync divisions use the selected scene tempo. Reverb families share a modulated hall with different decay tapers. Shimmer uses a pitch stage. |

In the repository only synthetic records are used for tests. Keep device firmware, original editor files, generated collections and reports local. The importer supports the two listed Stomp versions. Other family members and newer revisions need separate validation.

## Try it with the included fixture

Run these commands from the repository root. Use an existing mono or stereo 48 kHz dry guitar recording for the render. Choose a fresh output directory on subsequent runs.

```sh
cargo run --locked -p rifflumen-ampero -- convert \
  crates/rifflumen-ampero/tests/fixtures/A00-1.prst --out ./converted
cargo run --locked -p rifflumen -- --preset ./converted/A00-1.json \
  --render dry.wav wet.wav --stereo
```

To open the result in the terminal editor, omit `--render dry.wav wet.wav --stereo` and press **X**. The synthetic fixture is called “Fixture 01”. It has the [STRIKE layout](ampero.md#strike-preset) and retains the exported controls and original level mapping. The **5** shortcut recalls the calibrated built-in preset.

To reproduce the conversion and render check without your own recording, run `cargo test --locked -p rifflumen-ampero strike_converts_reloads_and_renders`. The test generates an input WAV, reloads the JSON through the library and checks that the stereo renderer produces a finite, nonzero signal.

## Convert your own files

```sh
cargo run -p rifflumen-ampero -- convert ./exports --out ./collection
cargo run -p rifflumen-ampero -- convert ./exports/Lead.prst --scene 2 --out ./second-scene
```

The directory command reads regular `.prst` files directly inside the directory in filename order. The output name comes from the filename. The display name comes from the patch. Input and output directories must be separate. Existing presets, packs and reports are protected against replacement.

Each file gets a JSON report under `reports/` in the output directory. It records the source path, decoded routing, active scenes, original block IDs, raw controls, switches, warnings and output path or failure. Check paths before sharing a report. Slot labels such as A4 and B1 refer to the original display order, even when earlier effects were omitted.

| Result | Meaning |
| --- | --- |
| Success | All selected effects mapped. Each native DSP approximation is listed. |
| Partial | A usable preset was saved with omissions, extra scenes, unavailable assets, unsupported settings or clamped values. |
| Failure | For example, the export was invalid, routing was unknown, the requested scene was absent, all effects were unsupported or a path was occupied. |

The CLI prints counts and exits nonzero if any file failed. Other files still run. A collision with an existing report appears in the terminal and leaves that report intact.

## Replacing effects with your own assets

For a single patch, specify occupied display slots. Each replacement takes the original switch state and uses the native file effect's initial controls. Use an amp-only NAM when also loading a cabinet.

```sh
cargo run -p rifflumen-ampero -- convert ./exports/Lead.prst --out ./packed \
  --nam A4=./head.nam --ir A5=./cab.wav
cargo run -p rifflumen -- --preset ./packed/Lead/preset.json --render dry.wav lead.wav --stereo
```

A successful replacement creates a portable folder using the library's packer. Move the whole folder together. The converter validates replacements at 48 kHz and uses the player's initial IR trim. Only paths you supply are opened. A missing or invalid replacement produces a warning and falls back to the native mapping where available.

User IR slots and Sound Clone slots need replacements. A Sound Clone is a vendor model and requires a separately supplied NAM substitute. No proprietary model or IR is extracted. Keep collections and assets outside the repository.

## Supported formats and mappings

The reader was tested with two local files managed by Ampero II 1.1.2 for macOS. The report's `revision` field records the observed patch marker (1 or 2). Both layouts use Base64 around a JSON byte array containing an LZO1X stream of little-endian tagged sections.

| Header bytes in decimal | Sections | Scene data |
| --- | --- | --- |
| `7 1 12 3 7 5` | 0–8 | 6,399 bytes without scene names |
| `7 1 12 3 7 5 2 2 3 6` | 0–9 | 6,439 bytes including five name fields |

Files over 128 KiB, expanded streams over 16 KiB and unfamiliar layouts are rejected. The A00-1 reference settings were checked separately against Stomp firmware **2.4.0 and 2.4.1** and the editor's 1.0.8 effect catalog. The repository fixture was built from scratch with the documented controls and blank ancillary settings. Firmware images and editor files are not included. An actual A00-1 editor export has yet to be tested.

| Source ID | Effect | Native mapping |
| --- | --- | --- |
| `0x0000001d` | Custom Gate | Threshold, attack and release with internal detection |
| `0x05000005` | Magic Wah | Range, Q, volume and position. Disabled in A00-1 |
| `0x03000000` | Green Drive | Gain, tone and volume |
| `0x07000035` | Marshell 800 | Brit 2204 gain, presence, master, bass, middle and treble |
| `0x09000017` | Dizzle 4×12 B | Synthetic V30 cabinet with fixed mic, volume and both cuts. 19 and 20001 Hz mean off. |
| `0x06000003` | Volume | Volume percentage |
| `0x0b000022` | Dual Delay | Scene tempo, four feedback paths, mix, cuts and level. Fixed quarter and dotted eighth divisions. |
| `0x0c00000d` | Concert | Pre-delay, decay, mix, low and high damping and modulation |

The table details the original STRIKE controls. The wider factory mappings above also apply to individual exports. Unrecognized algorithms are reported and skipped unless replaced. Values are rounded to native integer units and clamped to the shared parameter catalog. Patch level is estimated as linear amplitude relative to 50, converted to whole dB. Zero uses the native −48 dB floor. Individual eight-block STRIKE exports retain their +3 dB compensation at nonzero levels.

## Routing and scenes

- A serial chain uses lane A followed by POST. A00-1's B1 and B2 become POST 1 and 2, leaving parallel lane B empty.
- Independent paths use A and B with a common input and equal blend. For a split and merge inside A, the converter copies the common prefix into both lanes and places the suffix in POST. Branch levels and balance set the blend. Pan blocks precede the merge. Physical input selection, split filters, absolute mixer gain and hardware controller assignments are not reproduced.
- Each converted file starts with one source scene. For individual exports the default is scene 1. Select another active scene with `--scene 1` through `--scene 5` and a different output directory. Other active scenes remain in the report. Factory import writes all active scenes automatically. The TUI can store three [native scenes](manual.md#scenes) in a converted preset. Imported scene files remain separate. The standalone trails setting applies to recalls across the whole board. Hardware pedal-specific trail flags are not imported.

For library use, `rifflumen_ampero::decode` and `Patch::to_preset` work in memory. The CLI uses `rifflumen_ampero::convert` for the same conversion plus file handling, validation, reporting and packing.
