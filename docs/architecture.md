# Architecture

The public API lives in the rifflumen library. Its default executable is a terminal client. The DAW adapter is a separate workspace member. The [macOS GPUI client](../desktop/README.md) has its own Cargo workspace and lockfile. The library can be built with no terminal, MIDI or device dependencies.

```sh
bash tools/check-headless.sh
cargo doc --locked --no-deps --open
```

The macOS workflow runs [the headless checks](../tools/check-headless.sh) with default features disabled. Both the processor and the desktop library run their own tests. A normal dependency on Crossterm, Ratatui or GPUI, including a transitive one, fails the check.

## Data and processing

| Boundary | Responsibility |
| --- | --- |
| preset | Schema v1, parameter metadata, factory presets, scene snapshots and validation |
| editor/chain, editor/assets | Pedal positions, the shared split and external model or cabinet placement |
| editor/parameter, editor/routing, editor/macros | Parameter ranges, steps, defaults and performance controls |
| editor/bindings, editor/scenes | Controller assignments, expression endpoints and scene edits without a MIDI driver |
| library | Catalog, local storage, relative asset references, version validation and safe replacement |
| dsp, cabinet, crunch, strike | Fixed-size stereo processing, filters, oversampled nonlinear stages, delay lines and FFT convolution |
| live | Control-to-audio handoff and reclamation of prepared graphs |
| audio, midi | Device callbacks, channel routing, bounded telemetry, calibration, stream handoff and MIDI input |
| session | Active preset, editing history and publication to the live controller |
| session/monitoring, session/routes | Stream lifecycle, master controls, meters, calibration and validated route changes |
| session/programs | MIDI program order, save destinations and save-point updates |
| session/comparison | A/B measurement worker, cache and monitor correction |
| session/instruments, dsp/locks | [Instrument profiles](studio.md#instrument-profiles), preset links, private chains and input compensation before the pedalboard |
| session/shelf, session/setlist | Favorites, recent entries, rig snapshots, setlist edits and transactional recall |
| session/midi | Controller learning, switch edges, shortcut priorities, batched edits and program changes |
| persistence | Per-library lock, v1 session files, recovery checkpoints, safe restore and clean shutdown |
| i18n | Language tags, shared bilingual labels, messages and diagnostics |
| session/playback, session/looper | Shared practice, playback, loop and export commands |
| session/transport | Track decoding, loop region, practice controls and recording across monitor restarts |
| practice | Transport, re-amping, tempo, pitch, click, tuner and recording |
| wav | Block streaming for offline rendering using the same Rack |
| tui/input, tui/workbench | Global shortcuts, pointer dispatch, navigation and page-specific actions |
| tui/browser, tui/chain_keys, tui/midi, tui/playback | Map terminal controls to shared session commands |
| tui/view, tui/display | Rendering, mouse targets and incremental redraws |
| tui/recovery | Show the recovery prompt and apply restored preferences to the panel |
| terminal_text | CLI help, key hints and layout-specific labels |
| desktop/src/rig | Desktop selection, library browsing and dispatch to the shared session and store |
| desktop/src/view, desktop/src/art | GPUI layout, event dispatch, localized labels and mapping preset kinds to visual categories |
| [desktop/crates/rifflumen-ui](../desktop/crates/rifflumen-ui/README.md) | Reusable theme, controls, pedal graphics, meters, tuner display, waveform and standalone gallery. Depends only on GPUI. |
| plugin | Host parameters, preloaded program bank and variable-to-fixed buffer adapter |
| [crates/rifflumen-ampero](ampero-conversion.md) | Optional offline reader and CLI. Depends on the library with only `sharing` enabled. All Ampero export parsing and effect mappings stay here. |

A preset stores three ordered lists. Path A is the primary path. B runs in parallel from the same input, with a linear blend expressed as B's percentage. Empty B disables the split. The third list runs after the merge. Input trim precedes the split, preset level follows the common bus. Pedals may repeat. Each processor owns independent state. A frame is two f32 samples, with mono guitar input duplicated. The amp stages intentionally sum to mono. The post bus can generate and preserve width.

A nondefault optional `routing` object moves the first `prefix` units of A before the split. A nonzero `hz` enables complementary first-order low and high bands. The two `branches` apply sample delay, trim, balance and polarity before the blend. Each band receives a factor of two on return to compensate for the centered linear mix. Routing edits require a prepared replacement. An empty B preserves the serial path. Default settings omit the object so existing presets retain their layout.

### Real-time processing

- The ARM64 NEON WaveNet backend packs each matrix once. A layer writes its residual into the next layer's input window. It keeps up to 512 extra history rows per layer to reduce copying on short callbacks. Padding fills the last SIMD tile, but only valid frames advance the window. Auto retains the model's activation functions. Fast remains opt-in.
- The cabinet processes its first partition immediately. Each later stage starts at an offset equal to its partition length. Its forward FFT runs when the input partition fills, and its inverse FFT runs when the next callback needs the result. This spreads the work across callbacks without delaying the first tap. Reset discards any pending inverse FFT.
- Green Drive, Overdrive and Distortion share one channel state while the two input channels are bit-identical. Before processing the first differing block, they copy the current state to the right channel. Both channels then advance independently until reset, including through silence and mono passages.

Use [Lab](lab.md) to check the preset bank against a saved release baseline. Per-block processing time excludes device buffering and converter latency.

## Adding a frontend

The GPUI client enables `audio-devices` for audio I/O and session commands, plus `media` and `sharing`, with `default-features = false`. The terminal uses the broader `devices` feature to enable MIDI via midir. The macOS desktop client uses CoreMIDI directly to keep its Core Foundation dependencies compatible with GPUI. Selecting a source opens one input port. The callback queues CC and Program Change messages in a bounded ring buffer for the control thread. Enable `sharing` for portable preset folders. Keep UI cursors and view state private to the frontend. Construct a session on the control thread, then drive the same public API used by the TUI.

```rust
use rifflumen::{Format, Result, preset::factory, session::Session};

fn setup() -> Result<Session> {
    let format = Format { rate: 48_000, size: 128 };
    let mut session = Session::discover(factory(1), format, 0)?;
    session.set_master_db(-6);
    session.set_muted(true);
    Ok(session)
}
```

1. Inspect the endpoints and current board. Start monitoring only on explicit user action. Use Session::start and Session::stop.
2. Use `Session::change` for performance dials, `Session::edit` for a single change and `Session::edit_many` for a batch. Use `Session::recall_from` with the library entry when opening a preset, `Session::recall` for an unlabelled preset and `Session::recall_scene` for scene changes with tail handling. Only show the new state after success.
3. Use `set_master_db`, `set_muted`, `set_bypassed` and `set_trails` on the session. Commands publish changes directly. Use `select_input` and `select_output` with a zero-based device index and an optional channel or stereo pair. A pending selection keeps the previous live channel until handoff. Persist only `Selection::committed()`. Call `Session::poll` periodically, even when the UI is idle, to complete handoffs, report errors and collect retired data.
4. Read `Session::monitor_status` for playback and recording indicators. Call `Session::take_levels` once per meter refresh to drain the input, pre-limiter and protected peaks and read gain reduction. Request `Session::performance` only when displaying diagnostics. The reader calculates callback percentiles from fixed 256-sample windows.
5. Use `Session::save_as` for named presets and plugin slots. On `NeedsConfirmation`, ask the user before retrying with replacement enabled. A named save synchronizes the controller name and related undo revisions without publishing an audio edit. A slot export leaves the current save point alone. Save points carry the library entry through history and session restore. `rename_preset` updates file references and preserves unsaved changes. `overwrite_preset` checks the file against the save point before replacing it.
6. Read the transport through `Session::transport()`. Start a decode with `Session::load_track`, then call `Session::poll_track` until the request completes. A successful load invalidates source-dependent loudness estimates. Use the playback and loop commands to apply practice controls. The desktop drum grid reads the same `practice::drum_pattern` as the audio engine. Read `Session::loop_status` for the live phrase and export it while the loop is stopped and the monitor is still running. Use `Session::toggle_recording` to start or finish a take.
7. Use `Session::swap_sides` and `Session::set_matching` for A/B comparison. Call `Session::poll_comparison` with the visibility of the comparison view. A single worker measures when matching is enabled or levels are requested.
8. Keep one `session::Shelf` per library. Use `visit` and `toggle_favorite` for the browser. Pass the `recent()` or `favorites()` slice to the catalog when the corresponding filter is active. Use `append_song`, `move_song` and `remove_song` to edit the setlist. Use `Session::recall_song` with `shelf.setlist()` and update the selection on success.
9. Keep a `session::MidiController` across polls. Call `dispatch` with the active `MidiMode` and incoming messages. For asynchronous loading, `dispatch_until_recall` returns a `MidiRecall` and leaves subsequent events in the iterator. Resume dispatch after the recall finishes. Use `Suspended` during a modal save so held switches remain held. An explicit binding wins over a looper or setlist shortcut. Apply each `MidiChange` notification to the view, even if a later event in the batch fails. Only the client knows which page and cursor are visible.
10. Use `i18n::Language` for common labels and `Language::describe` for diagnostics. Keep keyboard shortcuts, window layout and CLI help in the respective frontend.

Keep file preparation, device enumeration and UI work on the control side. The live audio callbacks never wait on them.

Enable `sharing` for portable preset folders via `library::sharing::pack` and `import`. The terminal client enables it by default. Index a category with `library::Catalog::open` on the control thread. Reuse that index for filtering. The practice transport exposes the current position and beat. Track::waveform provides a compact peak overview prepared on the decoder thread.

## Editing a signal path

The frontend keeps key codes, pointer positions, scroll offsets and translated messages local. Send an [`Edit`](../src/editor/mod.rs) on the control thread when a gesture completes. Cancelling a drag leaves the active graph and undo history untouched.

```rust
use rifflumen::{editor::{Edit, Slot}, session::Session, Result};

fn move_to_post(session: &mut Session) -> Result<()> {
    let from = Slot { lane: 0, index: 0 };
    let to = Slot { lane: 2, index: session.board().lanes[2].len() };
    session.edit(Edit::Move { from, to })?;
    Ok(())
}
```

Slots are zero-based. A move targets a gap on the original board. Use `Slot::destination` for the preview. The entire pedal moves, including file references, scene snapshots and MIDI mappings. Shortening A caps the shared count at the remaining length. Reordering within A preserves the split position.

Pair `Session::begin_parameter_edit` and `Session::finish_parameter_edit` around a continuous drag. Each matching edit reaches the monitor immediately. The final value consumes one undo entry only if the parameter changed. A drag back to the original value preserves redo.

`Session::edit_many` applies commands in order to one working copy. It validates the result and prepares any required graph before committing one undo step. An error leaves the current sound and both history stacks intact. `MidiController` batches continuous MIDI values and flushes them before recalling a scene. A batch with no net change skips publication and preserves redo.

Use `Edit::apply_to` for offline work on a private copy. The caller owns final validation and graph preparation. `Session::apply` remains available for a complete candidate that should keep the current save point.

## Real-time boundary

Rack::prepare validates file paths and values, builds models, delay lines and partitioned convolution state. Rack::process expects exactly Format::size stereo frames and overwrites its input. Rack::reset invalidates histories and preserves prepared capacity. The WAV renderer streams fixed blocks, including a padded final block and a bounded tail.

The standalone input callback owns the running DSP. The output callback consumes stereo frames from a bounded SPSC queue. Channel changes crossfade. During a device switch a parked replacement stream must produce a callback before the old stream yields ownership. The control thread may wait for this handoff. The audio callbacks never wait for the control thread.

Controller::submit coalesces rapid edits in a single lock-free mailbox. Parameter changes reuse the graph. Structural changes build a replacement before publication and crossfade over one block. The old graph and control messages return to the control thread via a bounded queue. A full retirement queue defers an edit. A failed prepare leaves the previous processor and the pending update intact. Re-enabling a module clears its history to prevent old notes from returning.

Each comparison side has a bounded timeline of board revisions and a shared save point for edits to one preset. The controller submits only the active revision to the live graph. Undo, redo and side changes publish the candidate before changing history. A single analysis worker prepares an independent rack and estimates gated, K-weighted stereo loudness. The session caches results for up to 16 boards and invalidates the cache when the source changes. A matched side change publishes the new graph and its monitor gain in a single mailbox edit. The callback interpolates reciprocal monitor gains over the raw crossfade after capture and before playback mixing. This keeps level-matched copies of the same signal at a constant amplitude throughout the transition. Block time and queue samples cross the callback boundary through atomics.

A live recall can retain one outgoing graph in its existing edit box. The outgoing send fades before the first active delay or reverb on each branch or the common bus. Later blocks skip processors before those sends and feed silence. The tail ends at the estimated rack duration, capped at eight seconds with a short fade. Another replacement fades any older tail over one block. Retirement space is reserved before taking an edit, including the slot for an ending tail. No callback loads files or destroys retired graphs.

Capture copies dry mono and processed stereo into one two-second queue. A writer thread drains both tracks together. Click and backing audio are mixed after capture. The final monitoring stage ramps master gain and applies linked peak protection. Pitch detection runs on the control thread using decimated samples. Backing-track decoding runs on a worker, with a bounded file duration and a single pending request. Playback uses waveform-similarity overlap-add for independent speed and pitch.

The decoder keeps at most 262,144 stereo frames in scratch memory and spills longer tracks to an anonymous temporary file. Practice::load returns a Result and primes a reader before publishing a replacement. A worker exchanges four preallocated pages over bounded queues. Each page has 65,536 frames plus guard samples for overlapping grains. Playback requests the current and next pages and, when repeating, the first two pages of the loop. A cache miss holds the transport and silences the missing accompaniment or reamp signal. Only workers and the control thread access files. The control thread collects retired players and reports read failures.

The terminal continues polling the session, MIDI and background work independently of painting. Board meter changes update just their rectangle. Page edits, device changes, resizes and asynchronous results invalidate the full frame and rebuild mouse targets.

## Session persistence

Open [`persistence::Store`](../src/persistence/mod.rs) once before starting monitoring, MIDI or playback. Pass explicit startup choices in `Overrides`. Opening returns both a store and the outcome of reading the previous session. The store acquires the advisory lock on `.session.lock` before reading. Another instance may load the last clean session while the owner holds the lock.

1. Apply any returned `Restored` preferences and shelf. Check `Store::access` even after a load error. A valid crash copy can still be recovered in read-only mode.
2. When `needs_recovery()` is true, offer `recover`, `discard` or exit. A failed attempt leaves the copy available. Explicit preset selection defers recovery. A failed normal load protects the original session from later saves.
3. Call `Store::poll` with a borrowed `Snapshot` and an edit flag. Keep polling while `pending()` is true, even with monitoring off. On normal exit stop monitoring and call `finish`. Dropping the store drains a running write before releasing the lock.

The writer tracks the active board, save point and shelf. Search filters and cursors stay local to each view. Board and collection edits schedule an independent recovery snapshot after two quiet seconds, with a ten-second deadline for continuous edits. Only one background writer runs at a time. It serializes the same bounded schema used on clean exit and atomically replaces `recovery.json`. A successful final save atomically replaces `session.json` before retiring the crash copy.

See [recovery behavior](manual.md#recover-after-an-interruption) for explicit preset overrides and saved gain handling.

## Preset schema

Run `rifflumen --factory 5 --export-preset example.json` for a complete input file. Each pedal has a stable kind identifier, an enabled flag, an integer `values` array and optional file and MIDI fields. Parameter order, ranges and units come from `Kind::parameters()`. The array length is the parameter count padded to at least three entries for v1 compatibility. The first three `midi` entries map parameters and the fourth maps the on/off switch. Six optional bindings in `extra_midi` cover parameters four through nine. Validation precedes conversion to fixed-size control snapshots for the audio callback. File paths are resolved relative to the preset and may refer to files outside the library. Load only trusted presets and models.

Optional scene fields are omitted on boards without stored scenes. Each of three slots keeps global levels on the preset and a non-recursive parameter snapshot on each existing pedal. The editor validates each snapshot before publication. The live graph receives only current parameter values. Older readers with strict field validation cannot load presets containing the new fields.

Changing a published identifier, numeric meaning or routing convention requires a schema migration. Host parameter IDs, CLAP ID, VST3 class ID and AU component codes must remain stable across compatible releases.
