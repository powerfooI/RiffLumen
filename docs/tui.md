<img src="screenshots/rifflumen.png" width="80" height="80" alt="">

# RiffLumen for the terminal

[Project home](../README.md) &emsp; [English guide](guide.md) &emsp; [中文使用指南](guide.zh-CN.md) &emsp; [Terminal reference](manual.md)

The terminal app (TUI) shares the desktop app’s Rust audio engine, presets and library. Quit one before starting the other so the active session can be saved.

<picture>
  <source media="(max-width: 640px)" srcset="screenshots/strike-compact.png">
  <img src="screenshots/strike.png" width="100%" alt="STRIKE preset on the RiffLumen board with drive at 50%, tone at 80%, ambience at 13% and master at 0 dB">
</picture>

<p align="center">
  <kbd>5</kbd>&nbsp;STRIKE &emsp; <kbd>Tab</kbd>&nbsp;Next&nbsp;knob &emsp; <kbd>B</kbd>&nbsp;Bypass
</p>

## Quick start

From the repository root, build the terminal app with [Rust via rustup](https://rustup.rs/). The repository selects Rust 1.100.1. On macOS, install the Xcode Command Line Tools. On Debian or Ubuntu, install `pkg-config` and `libasound2-dev`. On Windows x64, use Rust's MSVC toolchain and install Visual Studio Build Tools with **Desktop development with C++** and a Windows SDK.

```sh
cargo build --release --locked
cargo run --release --locked -- --list
cargo run --release --locked
```

1. Monitoring always starts off. MASTER starts at 0 dB on first use. The TUI restores your last session on subsequent runs and offers [recovery after an interruption](manual.md#recover-after-an-interruption). **Turn down your headphones or speakers before you start monitoring.** To start with extra headroom, run `cargo run --release --locked -- --gain -18`. A terminal of at least 100 × 30 works best. Smaller windows use a compact layout.
2. Choose the input device with **↑ ↓** and the output device with **← →**. Use **C** to select the channel connected to your instrument and **P** to select the output pair feeding your headphones or speakers. On macOS, allow your terminal to access audio input when prompted.
3. Press **Space** to monitor, **5** to try STRIKE and **B** to compare the dry signal. Use **+** and **−** to adjust the level gradually. If you hear the guitar twice, check [direct monitoring](guide.md#02-set-up-audio-and-monitoring).
4. Press **X** to edit the chain and **S** to save. Press **J** for practice, then **R** to start or stop recording. Press **Y** on the practice page to play the same dry take through different presets.
5. Press **?** for help, **Esc** to return to the board and **Q** to quit. You can switch presets, models and channels while playing.

## Windows x64

Open PowerShell in Windows Terminal in the folder containing `rifflumen.exe`. For a source build, that folder is `target\release`. The first command checks processing offline, the second lists devices and the third starts the board with a lower master level.

```powershell
.\rifflumen.exe doctor --strike --seconds 1
.\rifflumen.exe --list
.\rifflumen.exe --gain -18
```

Windows audio uses ASIO only. Connect the interface and install its manufacturer's 64-bit ASIO driver before starting RiffLumen. Choose the same driver for input and output. You can change channels while playing. Stop monitoring or playback before switching drivers.

Start at `--rate 48000 --buffer 128` if supported. The driver may use a different buffer size. Check the ASIO control panel and match the processing block size to the device when possible. If `--list` reports no ASIO device, check that the interface is connected, close other applications holding the driver and restart RiffLumen. Board editing, `doctor` and `--render` work without a driver.

New libraries default to `%LOCALAPPDATA%\rifflumen`. See [library locations](manual.md#local-library) for older installations and overrides.

## Language

The terminal interface and command-line help default to English. Press **F6** or click the language button in the board header to switch between English and Simplified Chinese. The TUI remembers your choice on exit.

```sh
cargo run --release --locked -- --lang zh
cargo run --release --locked -- --lang en --help
```

Set `RIFFLUMEN_LANG=zh` or `RIFFLUMEN_LANG=en` in your shell profile to choose a default for future sessions. An explicit `--lang` takes precedence. See [language settings](manual.md#language) for details.

## Signal flow

Press <kbd>0</kbd> to load **DUAL**, then <kbd>X</kbd> to open the [chain editor](manual.md#editing-the-signal-chain). Classic Amp and British 800 run in parallel, panned left and right. Both feed the same 320 ms delay and room reverb.

<picture>
  <source media="(max-width: 640px)" srcset="screenshots/dual-compact.png">
  <img src="screenshots/dual.png" width="100%" alt="DUAL signal chain with one amp in each of lanes A and B, Delay selected in POST, and the effect bank below">
</picture>

<p align="center">
  <kbd>V</kbd>&nbsp;Next&nbsp;lane &emsp; <kbd>A</kbd>&nbsp;Add&nbsp;effect &emsp; <kbd>S</kbd>&nbsp;Save
</p>

Drag effects from the bank into **A**, **B** or **POST**. Leave B empty to hear A alone, or blend both lanes before the shared POST effects. The monitor path adds the backing track and metronome after the recording tap, then applies master gain and a stereo-linked limiter.

## Practice and recording

Press <kbd>J</kbd> to open [Practice](manual.md#practice-and-recording). Slow down a difficult passage without changing its key. The example below shows a backing track at **75% speed** with the metronome set to **100 BPM**.

<picture>
  <source media="(max-width: 640px)" srcset="screenshots/practice-compact.png">
  <img src="screenshots/practice.png" width="100%" alt="Practice view with the Night Drive waveform, playback speed set to 75% and pitch unchanged">
</picture>

<p align="center">
  <kbd>A</kbd>&nbsp;<kbd>B</kbd>&nbsp;Loop &emsp; <kbd>R</kbd>&nbsp;Record &emsp; <kbd>Y</kbd>&nbsp;Reamp
</p>

RiffLumen records a mono dry track and a stereo effects track together. Replay the dry take through different presets to compare tones on the same performance.

## Keyboard shortcuts

| Task | Controls |
| --- | --- |
| Play | **1–9** and **0** recall factory presets. **F2–F5** recall user slots. **M** mutes the monitor. **G** starts calibration. |
| Compare | **A** pins the current rig and selects a copy. Load another preset, then press **Tab** on the comparison page or **F7** while playing. **N** toggles [monitor loudness matching](manual.md#comparing-two-tones). |
| Scenes | **V** opens [Scenes](manual.md#scenes). **D** creates Clean, Rhythm and Lead from a board with empty slots. **F10–F12** recall them. **P** on this page toggles trails. |
| Performance | **H** on the board or **F9** shows [DSP time, callback P99, XRUN causes and limiter activity](manual.md#performance). Run [doctor](lab.md#offline-buffer-check) for an offline estimate. |
| Edit | **Ctrl+Z** undoes edits and **Ctrl+Y** redoes them. Press **X**. Drag effects from the bank or move cards between A, B and POST. Select a parameter with **Tab** and adjust with the arrow keys or mouse wheel. |
| Browse and save | Press **L** for the local library and **/** to search. Use `*` to star a preset, model or cabinet and **F** to cycle All, Favorites and Recent. Press **S** to save and **Tab** to target a plug-in slot. |
| Looper and drums | **U** opens the [phrase looper](manual.md#phrase-looper-and-drums). Press **Enter** to record, play or overdub. **D** changes the drum pattern. **P** stops the loop and **W** exports it. |
| Routing | **W** from the board opens [parallel routing](manual.md#parallel-routing). Adjust the shared prefix, crossover and two returns. |
| Setlist | **D** from the board opens the [setlist](manual.md#setlist). Add the current sound with **W** and recall with **Enter**. |
| Practice | **T** opens the tuner. In **J**, adjust speed and pitch, press **K** for the metronome, **H** to tap the tempo and **A** and **B** to mark a loop. |
| Record | **R** records mono dry and stereo wet WAVs together. Backing tracks, clicks and monitor gain stay out of the recording. |
| Analyze | [RiffLumen Lab](lab.md) aligns WAVs, generates loudness-matched A/B previews and benchmarks a bank against a saved audio baseline. |
| MIDI | List inputs with `--midi-list` and connect with `--midi 0`. Select an effect in **X** and press **Z** to learn a parameter CC or **Shift+Z** to learn a switch. [Map a footswitch or expression pedal](manual.md#scene-footswitches) with **Z** on the scene or chain page. |

## Command line

```sh
cargo run --release --locked -- --catalog
cargo run --release --locked -- --strike
cargo run --release --locked -- --inspect-ir cab.wav
cargo run --release --locked -- --nam amp.nam --ir cab.wav
cargo run --release --locked -- --factory 7 --export-preset glass.json
cargo run --release --locked -- --preset glass.json --render dry.wav glass.wav --stereo --gain -12
cargo run --release --locked -- --track backing.mp3 --buffer 256
cargo run --release --locked -- --preset glass.json --pack GlassRig
cargo run --release --locked -- --import GlassRig
```

Press **X** to adjust the [NAM engine, IR length and deduplication](manual.md#nam-and-cabinet-processing). Run with `--help` for the available options. The default build produces the terminal application. Run `python3 tools/bundle.py` to build [plug-ins](plugins.md) under `target/bundles` without installing them.

## Factory presets

All factory sounds are independent implementations. [STRIKE](ampero.md#strike-preset) recreates the eight-block layout of factory preset A00-1, including separate overdrive, amp head, cabinet, stereo dual delay and concert hall reverb. The factory trims, amp EQ and ambience reflect USB comparisons with the hardware.

[Import the Ampero II Stomp factory bank](ampero-conversion.md#factory-bank) from a local 2.4.0 or 2.4.1 update, or convert individual `.prst` exports. The offline converter builds editable approximations of all 99 factory patches. Press **L** and search for a bank number with **/**.
