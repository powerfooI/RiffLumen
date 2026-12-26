# Verify the macOS desktop app

Run from the repository root. Keep the revision, macOS version, architecture and build settings with each result. Start with the [workspace checks](../CONTRIBUTING.md#local-checks) and the [desktop checks](README.md#development).

## Compare complete desktop sessions

Use the optional profiling build on a logged-in Mac. It opens the GPUI app with a disposable library, no audio endpoints and no MIDI connection. It never selects the system microphone or speakers. Leave the window visible and untouched until it closes.

```sh
cargo build --manifest-path desktop/Cargo.toml --locked --release --features profiling
desktop/target/release/rifflumen-desktop --profile 6 > desktop-window.json
```

For an occluded or locked display, run the alternative below. This builds GPUI scenes offscreen on meter changes and excludes presentation to Metal. Compare runs in the same mode.

```sh
desktop/target/release/rifflumen-desktop --profile 6 --layout > desktop-layout.json
```

The number sets measurement time per phase in seconds, from 1 to 60. Each phase has a one-second warm-up. The sequence covers idle, silent monitoring, STRIKE with a repeating synthetic A2 pluck, the tuner, a two-second phrase with Funk drums, and idle after stopping. The looper duration follows the UI clock. For sample-accurate sound comparisons use [Lab](../docs/lab.md#benchmark-and-check-regressions).

- `cpu_percent_one_core` uses the change in user and system CPU time for the whole process divided by elapsed time. A reading of 100 represents one fully occupied logical core. The test thread also contributes.
- `footprint_mib` and `resident_mib` are end-of-phase snapshots of Darwin physical footprint and resident size. They account for different kinds of memory. Do not add them together.
- `meter_draws` counts renders of the meter view. Silence can leave the display unchanged. A non-silent measurement with no redraws or no output fails the run.
- `callbacks` measures elapsed time for the paired input and output callbacks on a paced worker. The default budget is 2,667 µs at 48 kHz and 128 frames. Check P99, maximum and blocks above budget. These figures exclude waiting for the next block. Actual device scheduling, latency and hardware XRUNs require a separate test.

Compare at least three alternating runs with identical settings and report the median for each phase. Record raw JSON outside the repository. Run Instruments separately when investigating a change. Attach Time Profiler to the profiling process so the trace includes both the main thread and `offline-monitor`. Exclude instrumented runs from timing comparisons.

## Test the local archive

```sh
python3 desktop/release.py desktop/target/local-check
cd desktop/target/local-check
shasum -a 256 -c *.sha256
```

Choose a new destination for each build. The script builds the regular app in a clean staging directory, signs it locally and archives it. It extracts the ZIP, checks the signature and localized microphone permission text, and launches the extracted app twice in a temporary library. The second launch should restore CLEAN and Simplified Chinese. The verified app, ZIP and SHA-256 file remain together. This command does not install the app or publish anything. A public download still needs distribution signing, notarization and validation on a separate Mac.

## Run a muted device soak

Set the interface to 48 kHz and use its exact name as both the input and output. Supply a dry WAV and optionally one or more local preset files. Keep private recordings and logs outside Git.

```sh
cargo run --release --locked --example soak -- "Interface name" /path/to/dry.wav /path/to/local.json
```

The test runs for 30 minutes at 128 frames, loops the DI, switches between CLEAN, STRIKE, DUAL and any supplied presets every 30 seconds, and mutes software output. Set `RIFFLUMEN_SOAK_MINUTES=2` for a short smoke test. Check the input and output counts, callback timings and XRUN counters in the ten-second samples. A stopped stream, stalled playback or nonzero XRUN count fails the run. Check audible playback and physical reconnection separately.

For the extended macOS check, build first so compilation stays outside the test interval. Use a private directory for the log. The system time tool reports CPU seconds and maximum resident memory for the process. Estimate the percentage of one logical core as 100 × (user + system) / real. Compare memory after warm-up across repeated visits to the same presets.

```sh
cargo build --locked --release --example soak
RIFFLUMEN_SOAK_MINUTES=120 caffeinate -i /usr/bin/time -l target/release/examples/soak "Interface name" /path/to/dry.wav /path/to/local.json > /tmp/rifflumen-soak.log 2>&1
```

Expect 721 samples from 0 to 7,200 seconds. Keep any nonzero result with its timestamp, even if the stream continues. Check device reports against CoreAudio logs before attributing them to DSP. One missed device cycle can yield reports from both endpoints. Test real sleep/wake, controller reconnection and listening separately.

For a preset comparison, render the same DI through all ten factory boards on both revisions. Check integrated loudness and true peak before level matching for listening. Repeat with hotter copies of the DI and keep the input peaks below full scale.

## Test with an instrument and controller

Record the build, interface model, input channel, output pair, controller and monitoring setup. Start with a low listening level and disable the interface's direct monitor for the listening checks. Use a disposable library. Mark each row **pass**, **fail** or **untested** and record the actual result.

| Check | What to verify |
| --- | --- |
| First launch | Monitoring is off. Choose the input and output, start with Space and confirm microphone access. Play one note. M silences the software path and unmuting restores it. |
| Sustained playback | Play CLEAN and STRIKE, then a local NAM and IR if available. Record F9 callback P99 and all three XRUN counters before and after ten minutes. Listen for clicks and unexpected level changes while resizing and switching pages. |
| Device handoff | Switch a channel or device while monitoring. Confirm the new route after handoff. With volume down, test disconnection and recovery. Verify that an unavailable route cannot silently replace a working one. |
| Tuner and take | Check an A string against a reference tuner. Record with R, finish and replay the dry and wet takes. Verify pitch, stereo routing, duration and the absence of backing audio in both files. |
| Looper | With U, enable drums and bar sync. Record and close a phrase, overdub, undo, redo and try reverse and half speed. Press P then W before stopping monitoring. Check that the exported WAV plays forward at the original speed without drums. |
| MIDI | Select a port with F5. Learn a CC with Z, test both expression endpoints and recall a scene. Hold and release a footswitch. Check the next press, unplug the controller and reconnect. Verify that saved assignments survive a restart. |
| Resume | Loop a backing track with a pitch change, record, quit and reopen. Check the project card and latest take. Continue without starting playback or monitoring. Test a moved track with Relink. |
| Versions | Reamp twice. Confirm three versions, mark one with a star and note, reopen and restore its settings. Hide an external test model and confirm that a failed restore leaves the current rig intact. |
| Stage | Verify F2, F, scenes, pedal switches, click and tap tempo. Open the tuner and return with the previous mute state. Try an unlisted rig, previous/next CC and a program change. |
| Format | While monitoring, check that a failed NAM load leaves the stream running. Finish recording, export the loop and try Stop & apply. Confirm monitoring stays off after success. |
| Restart | Save the edited preset, quit and reopen. Confirm the preset and saved routing, with monitoring off. Check the language and that MIDI starts disconnected. |
