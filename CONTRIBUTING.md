# Contributing to RiffLumen

Read [the architecture notes](docs/architecture.md) before changing device ownership, graph updates or preset storage. Small, focused changes are easier to audition and review.

## Where changes belong

| Change | Start here | Verify with |
| --- | --- | --- |
| Effect parameters and processing | [Preset catalog](src/preset.rs), [DSP](src/dsp/mod.rs) | An impulse or fixed input in [audio path tests](tests/audio_path.rs) |
| Live transitions and device callbacks | [Live controller](src/live.rs), [audio adapter](src/audio.rs) | Offline block tests in the affected module |
| Preset edits, MIDI mappings and routing | [Editor](src/editor/mod.rs), [preset schema](src/preset.rs) | `cargo test --locked --lib --no-default-features editor::` and [offline session tests](src/session/offline.rs) |
| History, saving and program changes | [Session](src/session.rs), [programs](src/session/programs.rs), [library](src/library.rs) | Save points, undo, rejected files and A/B isolation |
| Backing tracks and recording | [Transport](src/session/transport.rs), [practice engine](src/practice/mod.rs) | Decode failure, loop boundaries and dry/wet capture |
| Collections and MIDI dispatch | [Shelf](src/session/shelf.rs), [MIDI controller](src/session/midi.rs) | Run `bash tools/check-headless.sh` for session tests |
| Keyboard, mouse and terminal focus | [Input](src/tui/input.rs), [workbench](src/tui/workbench.rs), [MIDI focus](src/tui/midi.rs) | [Terminal tests](src/tui/tests.rs) and focused cases under [tests](src/tui/tests) |
| Terminal rendering | [Views](src/tui/view.rs), [terminal labels](src/terminal_text.rs) | Both languages and layouts, following [visual evidence](.agents/skills/visual-evidence/SKILL.md) |
| Crash recovery and desktop preferences | [Store](src/persistence/mod.rs), [schema](src/persistence/state.rs) | [Store tests](src/persistence/tests.rs) and [prompt tests](src/tui/tests/recovery.rs) with a temporary library |
| Host integration, Ampero conversion or benchmarks | [Plugin](plugin), [converter](crates/rifflumen-ampero), [lab](crates/rifflumen-lab) | Run the affected package tests and the full workspace checks |

Put shared user actions in the library so another frontend can call them without terminal events. Keep key bindings, layout-specific text and drawing in the client. Add unit tests beside the implementation and public API integration tests in the package's `tests/` directory. For a bug, include a reproduction that fails on the original revision. Separate behavior changes from file moves so reviewers can verify each step.

## Fast development loop

Run these shortcuts from the repository root. Choose the smallest target that covers the change. The check commands skip final code generation and linking. The build and run commands use the incremental `play` profile.

| Working on | Check | Build | Run |
| --- | --- | --- | --- |
| Core library and DSP, without device support | `cargo check-dsp` | `cargo build-dsp` | Library |
| Session, devices, MIDI, media and sharing, without a UI | `cargo check-session` | `cargo build-session` | Library |
| Terminal app | `cargo check-tui` | `cargo build-tui` | `cargo play-tui` |
| macOS desktop app | `cargo check-gpui` | `cargo build-gpui` | `cargo play-gpui` |

For terminal layout edits, use `cargo build --locked` to rebuild the default TUI with the faster `dev` settings. Switch to `cargo play-tui` when you want to hear the result.

Pass application arguments after `--`. For example, `cargo play-tui -- doctor --strike --seconds 5` exercises the signal path offline. To open the desktop app with a disposable library, run `cargo play-gpui -- --home "$(mktemp -d)" --factory 5`.

Both workspaces read [the shared Cargo configuration](.cargo/config.toml). The `dev`, `test` and `play` profiles keep line tables for backtraces. For full debugger information, run `CARGO_PROFILE_DEV_DEBUG=2 cargo build --locked`. The `play` profile optimizes the `rifflumen` package (including its TUI), FFT and NAM code. GPUI and the desktop shell keep development optimization settings. The first build creates a separate cache under `target/play` or `desktop/target/play`. Keep using the same profile while iterating. Use release builds for performance comparisons and packaging.

### Share compiler results across worktrees

On macOS and Linux, add `rustc-wrapper = "tools/rustc-wrapper.sh"` to the `[build]` section of `.cargo/local.toml` in each checkout that should use the [Bash wrapper](tools/rustc-wrapper.sh). It applies to both workspaces. With `sccache` on your PATH (`brew install sccache` on macOS), these checkouts share a 2 GiB cache under `~/.cache/rifflumen/`. On Windows leave the wrapper unset so Cargo can invoke Rust directly.

With the wrapper enabled, the main checkout keeps Cargo's incremental compilation defaults. Linked worktrees skip incremental compilation to save space. Use `CARGO_INCREMENTAL=1 cargo check-dsp` to opt back in or `RUSTC_WRAPPER= cargo check-dsp` to bypass the wrapper entirely. Keep `target/` and `desktop/target/` local to each checkout so one branch cannot reuse another branch's executable.

## Local checks

Use the toolchain in rust-toolchain.toml. Linux builds require ALSA development headers and pkg-config. The macOS plugin build also uses the native C++ toolchain. A core-only build works without audio devices.

```sh
cargo fmt --all --check
bash tools/check-headless.sh
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
cargo build --release --locked
python3 tools/bundle.py
```

The [GPUI client](desktop/README.md#development) has a separate macOS build and test suite. Run its checks when changing desktop controls or shared session APIs.

## Audio changes

- Run `cargo test --locked --lib session::offline` for the session-to-audio path. The [offline driver](src/audio/offline.rs) feeds mono input into the device callbacks and drains stereo output. Use [session commands](src/session/offline.rs) to make changes so a missing publication fails the test. Hardware scheduling and latency still require a real interface.
- Keep callback code bounded. Prepare files, FFT plans and memory outside processing. Reclaim expensive objects on the control thread.
- Keep the processing path independent of terminal state. Add parameter bounds, units and defaults to the shared catalog. Preserve saved presets and host parameter IDs.
- Add a focused regression test for an actual invariant or bug. Prefer deterministic input signals, impulse responses and known routing or timing properties. Avoid device-dependent tests, large golden files and full-terminal snapshots.
- For tone changes, include the sample rate, buffer size, input level, settings and repeatable A/B procedure. For performance changes, compare release builds on the same machine and report per-block timing separately from device latency.
- For a UI change, try the full and compact layouts, keyboard controls, mouse targeting, muted operation, device removal and recovery from a failed asset load.

## Interface languages

Pair English and Simplified Chinese labels in [the shared catalog](src/i18n/catalog.rs). Put shortcuts, terminal layouts and CLI prompts in [terminal text](src/terminal_text.rs). Use the paired format strings for dynamic text so the compiler checks arguments in both languages. Update [English help](src/i18n/help.en.txt) and [Chinese help](src/i18n/help.zh.txt) together when changing CLI options.

Each frontend owns its language choice and can use [shared diagnostics](src/i18n.rs). Keep translated text out of audio callbacks, preset data and host parameter identifiers. Test both languages at 40 × 13 and at a full terminal size. Check that **F6** and the header button switch languages without interrupting text entry.

## Reporting a problem

Include the application version, OS and CPU, audio interface, routing, sample rate, buffer size, actions leading to the problem, and any XRUN or clipping indicators. Redact private paths. Provide a short synthetic input or a reproduction recipe whenever possible. Do not commit personal recordings, proprietary captures, API keys or model files without redistribution rights.
