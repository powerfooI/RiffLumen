<h1 align="center">RiffLumen</h1>

<p align="center">
  <strong>A source-available guitar and bass pedalboard for your terminal</strong>
</p>

<p align="center">
  <a href="#quick-start">Quick&nbsp;start</a> ·
  <a href="docs/manual.md">Manual</a> ·
  <a href="docs/ampero.md">Ampero</a> ·
  <a href="docs/lab.md">Lab</a> ·
  <a href="docs/plugins.md">Plug-ins</a>
</p>

<picture>
  <source media="(max-width: 640px)" srcset="docs/screenshots/strike-compact.png">
  <img src="docs/screenshots/strike.png" width="100%" alt="STRIKE preset on the RiffLumen board with drive at 50%, tone at 80%, ambience at 13% and master at 0 dB">
</picture>

<p align="center">
  <kbd>5</kbd>&nbsp;STRIKE &nbsp; · &nbsp; <kbd>Tab</kbd>&nbsp;Next&nbsp;knob &nbsp; · &nbsp; <kbd>B</kbd>&nbsp;Bypass
</p>

Plug into an audio interface and play through ten built-in presets, or load your own NAM models and cabinet impulse responses (IRs). The terminal app, offline WAV renderer and CLAP, VST3 and AUv2 plug-ins share the same Rust audio engine.

## Quick start

Install Rust through rustup. The repository selects Rust 1.100.1. On macOS, install the Xcode Command Line Tools. On Debian or Ubuntu, install `pkg-config` and `libasound2-dev`. On Windows, use the MSVC toolchain.

```sh
cargo build --release --locked
cargo run --release --locked -- --list
cargo run --release --locked
```

1. Monitoring always starts off. MASTER starts at 0 dB on first use. The TUI restores your last session on subsequent runs and offers [recovery after an interruption](docs/manual.md#recover-after-an-interruption). **Turn down your headphones or speakers before you start monitoring.** For the previous starting level, run `cargo run --release -- --gain -18`. A terminal of at least 100 × 30 works best. Smaller windows use a compact layout.
2. Check that IN receives your dry instrument signal and OUT feeds your headphones or speakers. For an Ampero II Stomp, the defaults are CH 07 in and CH 01–02 out. On macOS, allow your terminal to access audio input when prompted.
3. Press **Space** to monitor, **5** to try STRIKE and **B** to compare the dry signal. Use **+** and **−** to adjust the level gradually. If you hear the guitar twice, check [direct monitoring](docs/ampero.md).
4. Press **X** to edit the chain and **S** to save. Press **J** for practice, then **R** to start or stop recording. Press **Y** on the practice page to play the same dry take through different presets.
5. Press **?** for help, **Esc** to return to the board and **Q** to quit. You can switch presets, models, devices and channels while playing.

## Language

The terminal interface and command-line help default to English. Press **F6** or click the language button in the board header to switch between English and Simplified Chinese. The TUI remembers your choice on exit.

```sh
cargo run --release -- --lang zh
cargo run --release -- --lang en --help
```

Set `RIFFLUMEN_LANG=zh` or `RIFFLUMEN_LANG=en` in your shell profile to choose a default for future sessions. An explicit `--lang` takes precedence. See [language settings](docs/manual.md#language) for details.

## Signal flow

Press <kbd>0</kbd> to load **DUAL**, then <kbd>X</kbd> to open the [chain editor](docs/manual.md#editing-the-signal-chain). Classic Amp and British 800 run in parallel, panned left and right. Both feed the same 320 ms delay and room reverb.

<picture>
  <source media="(max-width: 640px)" srcset="docs/screenshots/dual-compact.png">
  <img src="docs/screenshots/dual.png" width="100%" alt="DUAL signal chain with one amp in each of lanes A and B, Delay selected in POST, and the effect bank below">
</picture>

<p align="center">
  <kbd>V</kbd>&nbsp;Next&nbsp;lane &nbsp; · &nbsp; <kbd>A</kbd>&nbsp;Add&nbsp;effect &nbsp; · &nbsp; <kbd>S</kbd>&nbsp;Save
</p>

Drag effects from the bank into **A**, **B** or **POST**. Leave B empty to hear A alone, or blend both lanes before the shared POST effects. The monitor path adds the backing track and metronome after the recording tap, then applies master gain and a stereo-linked limiter.

## Practice and recording

Press <kbd>J</kbd> to open [Practice](docs/manual.md#practice-and-recording). Slow down a difficult passage without changing its key. The example below shows a backing track at **75% speed** with the metronome set to **100 BPM**.

<picture>
  <source media="(max-width: 640px)" srcset="docs/screenshots/practice-compact.png">
  <img src="docs/screenshots/practice.png" width="100%" alt="Practice view with the Midnight Shuffle waveform, playback speed set to 75% and pitch unchanged">
</picture>

<p align="center">
  <kbd>A</kbd>&nbsp;<kbd>B</kbd>&nbsp;Loop &nbsp; · &nbsp; <kbd>R</kbd>&nbsp;Record &nbsp; · &nbsp; <kbd>Y</kbd>&nbsp;Reamp
</p>

RiffLumen records a mono dry track and a stereo effects track together. Replay the dry take through different presets to compare tones on the same performance.

## Keyboard shortcuts

| Task | Controls |
| --- | --- |
| Play | **1–9** and **0** recall factory presets. **F2–F5** recall user slots. **M** mutes the monitor. **G** starts calibration. |
| Compare | **A** pins the current rig and selects a copy. Load another preset, then press **Tab** on the comparison page or **F7** while playing. **N** toggles [monitor loudness matching](docs/manual.md#comparing-two-tones). |
| Scenes | **V** opens [Scenes](docs/manual.md#scenes). **D** creates Clean, Rhythm and Lead from a board with empty slots. **F10–F12** recall them. **P** on this page toggles trails. |
| Performance | **H** on the board or **F9** shows [DSP time, callback P99, XRUN causes and limiter activity](docs/manual.md#performance). Run [doctor](docs/lab.md#offline-buffer-check) for an offline estimate. |
| Edit | **Ctrl+Z** undoes edits and **Ctrl+Y** redoes them. Press **X**. Drag effects from the bank or move cards between A, B and POST. Select a parameter with **Tab** and adjust with the arrow keys or mouse wheel. |
| Browse and save | Press **L** for the local library and **/** to search. Use `*` to star a preset, model or cabinet and **F** to cycle All, Favorites and Recent. Press **S** to save and **Tab** to target a plug-in slot. |
| Looper and drums | **U** opens the [phrase looper](docs/manual.md#phrase-looper-and-drums). Press **Enter** to record, play or overdub. **D** changes the drum pattern. **P** stops the loop and **W** exports it. |
| Routing | **W** from the board opens [parallel routing](docs/manual.md#parallel-routing). Adjust the shared prefix, crossover and two returns. |
| Setlist | **D** from the board opens the [setlist](docs/manual.md#setlist). Add the current sound with **W** and recall with **Enter**. |
| Practice | **T** opens the tuner. In **J**, adjust speed and pitch, press **K** for the metronome, **H** to tap the tempo and **A** and **B** to mark a loop. |
| Record | **R** records mono dry and stereo wet WAVs together. Backing tracks, clicks and monitor gain stay out of the recording. |
| Analyze | [RiffLumen Lab](docs/lab.md) aligns WAVs, generates loudness-matched A/B previews and benchmarks a bank against a saved audio baseline. |
| MIDI | List inputs with `--midi-list` and connect with `--midi 0`. Select an effect in **X** and press **Z** to learn a parameter CC or **Shift+Z** to learn a switch. [Map a footswitch or expression pedal](docs/manual.md#scene-footswitches) with **Z** on the scene or chain page. |

## Command line

```sh
cargo run --release -- --catalog
cargo run --release -- --strike
cargo run --release -- --inspect-ir cab.wav
cargo run --release -- --nam amp.nam --ir cab.wav
cargo run --release -- --factory 7 --export-preset glass.json
cargo run --release -- --preset glass.json --render dry.wav glass.wav --stereo --gain -12
cargo run --release -- --track backing.mp3 --buffer 256
cargo run --release -- --preset glass.json --pack GlassRig
cargo run --release -- --import GlassRig
```

Press **X** to adjust the [NAM engine, IR length and deduplication](docs/manual.md#nam-and-cabinet-processing). Run with `--help` for the available options. The default build produces the terminal application. Run `python3 tools/bundle.py` to build [plug-ins](docs/plugins.md) under `target/bundles` without installing them.

## Project status

The 0.2 series focuses on local playing and recording. Use your own models, IRs and tracks without an account. The terminal and host-provided plug-in controls are available today. A standalone desktop GUI, online Tone3000 search and community uploads are not yet available.

All factory sounds are independent implementations. [STRIKE](docs/ampero.md#strike-preset) recreates the eight-block layout of factory preset A00-1, including separate overdrive, amp head, cabinet, stereo dual delay and concert hall reverb. Its sound has yet to be calibrated against Ampero hardware recordings.

[Import the Ampero II Stomp factory bank](docs/ampero-conversion.md#factory-bank) from a local 2.4.0 or 2.4.1 update, or convert individual `.prst` exports. The offline converter builds editable approximations of all 99 factory patches. Press **L** and search for a bank number with **/**.

## License

RiffLumen uses the [MIT + NO CLAUDE License (MITNC-1.0)](LICENSE). It permits commercial use subject to its terms. Section 2 excludes Anthropic and the other parties defined there. Redistributions must carry the copyright notice, permission notice and Section 2.

Third-party components retain their own licenses. Users supply their own models, IRs and audio. See [dependencies and distribution](docs/dependencies.md).

[Architecture](docs/architecture.md) · [Contributing](CONTRIBUTING.md)
