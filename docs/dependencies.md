# Dependencies and distribution

The RiffLumen sources use the [MIT license](../LICENSE). Cargo.lock records resolved crate versions. Build artifacts, music, external captures and impulse responses are excluded from source control.

| Role | Dependencies |
| --- | --- |
| Audio devices and MIDI | cpal, midir |
| Audio models and filtering | nam-rs, rustfft |
| Lock-free handoff | crossbeam-utils, rtrb |
| Wave and backing files | hound, symphonia, bytemuck, tempfile |
| Preset serialization and asset checksums | serde, serde_json, sha2 |
| Offline Ampero converter | base64, lzo, crc32fast |
| Terminal | crossterm, ratatui-core, ratatui-crossterm, unicode-width |
| Plug-in adapters | nice-plug, clap-wrapper on macOS |

The ARM64 WaveNet kernel adapts the activation equations from nam-rs 0.5.1. Include its [MIT notice](../src/dsp/neural/LICENSE-nam-rs) when redistributing the code or binaries.

Use `cargo tree --workspace --locked` to inspect the active graph, including build dependencies. For resolved license metadata, inspect the packages in `cargo metadata --locked --format-version 1`. Binary releases should include applicable third-party license texts and notices. Check vendored native sources in the AU wrapper separately. The local bundle builder produces development builds.

RiffLumen does not ship third-party NAM models, IR files, factory hardware preset files or songs. Audio equipment and product names in the documentation identify devices and reference tones. No endorsement or compatibility certification is implied.
