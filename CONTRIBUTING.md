# Contributing to RiffLumen

Read [the architecture notes](docs/architecture.md) before changing device ownership, graph updates or preset storage. Small, focused changes are easier to audition and review.

## Local checks

Use the toolchain in rust-toolchain.toml. Linux builds require ALSA development headers and pkg-config. The macOS plugin build also uses the native C++ toolchain. A core-only build works without audio devices.

```sh
cargo fmt --all --check
cargo check --lib --no-default-features --locked
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
cargo build --release --locked
python3 tools/bundle.py
```

## Audio changes

- Keep callback code bounded. Prepare files, FFT plans and memory outside processing. Reclaim expensive objects on the control thread.
- Keep the processing path independent of terminal state. Add parameter bounds, units and defaults to the shared catalog. Preserve saved presets and host parameter IDs.
- Add a focused regression test for an actual invariant or bug. Prefer deterministic input signals, impulse responses and known routing or timing properties. Avoid device-dependent tests, large golden files and full-terminal snapshots.
- For tone changes, include the sample rate, buffer size, input level, settings and repeatable A/B procedure. For performance changes, compare release builds on the same machine and report per-block timing separately from device latency.
- For a UI change, try the full and compact layouts, keyboard controls, mouse targeting, muted operation, device removal and recovery from a failed asset load.

## Interface languages

Keep English and Simplified Chinese labels together in [the message catalog](src/i18n/catalog.rs). Use the paired format strings for dynamic text so the compiler checks arguments in both languages. Update [English help](src/i18n/help.en.txt) and [Chinese help](src/i18n/help.zh.txt) together when changing CLI options.

The terminal owns the language choice. Keep translated text out of audio callbacks, preset data and host parameter identifiers. Test both languages at 40 × 13 and at a full terminal size. Check that **F6** and the header button switch languages without interrupting text entry.

## Reporting a problem

Include the application version, OS and CPU, audio interface, routing, sample rate, buffer size, actions leading to the problem, and any XRUN or clipping indicators. Redact private paths. Provide a short synthetic input or a reproduction recipe whenever possible. Do not commit personal recordings, proprietary captures, API keys or model files without redistribution rights.
