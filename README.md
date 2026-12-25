<p align="center">
  <img src="docs/screenshots/rifflumen.png" width="80" height="80" alt="">
</p>

<h1 align="center">RiffLumen</h1>

<p align="center">
  <strong>A guitar and bass pedalboard for macOS, built with Rust and GPUI.</strong><br>
  Blend two amps, slow down a backing track and try new tones on the same take.
</p>

<p align="center">
  <a href="#quick-start">Quick start</a> &emsp;
  <a href="docs/desktop-guide.md">English guide</a> &emsp;
  <a href="docs/desktop-guide.zh-CN.md">中文指南</a>
</p>

![RiffLumen with the Brit 2204 amp selected, two parallel signal paths and shared delay and reverb](docs/screenshots/readme/pedalboard.webp)

**Try this sound.** Load **STRIKE** and [build a second chain](docs/desktop-guide.md#11-add-move-and-replace-effects) with **Compressor → Classic Amp → Chorus** in row **B**. Set the blend to **65% A / 35% B**. Both paths share the delay and reverb in **POST**. Choose **Save copy** to keep your version.

## Quick start

RiffLumen runs locally and includes ten factory presets. Install [Rust via rustup](https://rustup.rs/), Python 3 and the Xcode Command Line Tools on your Mac. Run these commands from the repository root to build and open the app.

```sh
cd desktop
open "$(python3 bundle.py)"
```

1. Plug your instrument into an audio interface. Turn down your headphones or speakers. Monitoring starts off.
2. Click **IN** to [select your instrument channel](docs/desktop-guide.md#03-select-an-input-and-an-output) and **OUT** to select your listening pair.
3. Choose **Factory → CLEAN** and press <kbd>Space</kbd> to start monitoring. Allow microphone access when prompted. Play a note, check the **IN** meter and bring the volume up gradually.
4. Press <kbd>T</kbd> to [tune silently](docs/desktop-guide.md#05-tune-one-string-at-a-time). Press it again to return to your previous mute setting.

![The chromatic tuner detects an in-tune A2 at 110 Hz with Mute output enabled](docs/screenshots/readme/tuner.webp)

[No sound? Check the signal path](docs/desktop-guide.md#22-trace-a-missing-or-unexpected-sound) &emsp; [Keyboard shortcuts](desktop/README.md#shortcuts) &emsp; <kbd>F6</kbd> English / 简体中文

## Practice and record

Press <kbd>J</kbd> and drop a backing track into **Practice**. Drag the playhead to any position or use <kbd>←</kbd> and <kbd>→</kbd> to jump five seconds. Mark the start with <kbd>A</kbd> and the end with <kbd>B</kbd>. Try [looping the passage](docs/desktop-guide.md#12-slow-down-a-difficult-passage) at **75%** speed without changing pitch.

![Practice looping from 6 to 18 seconds at 75% speed, with dry and wet playback controls for Take 01](docs/screenshots/readme/practice.webp)

With monitoring on, press <kbd>R</kbd> to start recording and again to finish. Each take saves two WAV files without the backing track or metronome. Open **Recordings** to listen back.

- **Dry** plays the unprocessed mono input.
- **Wet** plays the stereo sound with the effects you used while recording.
- **Dry through current rig** lets you change amps or pedals as the original performance plays.

You can play **Dry** and **Wet** with monitoring off. Turn it on to run a take through the current rig.

## Compare two tones

With monitoring on, open [**A/B**](docs/desktop-guide.md#15-compare-two-sounds-at-equal-level) on the pedalboard. Keep your sound on **A**, select **B** and load another preset. Press <kbd>Y</kbd> to replay the latest dry take from this session. Turn on **Level match** with <kbd>N</kbd> and press <kbd>F7</kbd> to switch between rigs.

![A/B comparison of the edited STRIKE preset and CLEAN using the same dry take, with Level match enabled](docs/screenshots/readme/compare.webp)

Here, RiffLumen turns down STRIKE by **8.1 dB** to match the estimated loudness of CLEAN. This only changes what you hear during the comparison. Your recording and saved presets stay unchanged.

_Screenshots use an offline test signal and an example audio interface._

## Explore RiffLumen

- **Tone** &ensp; [Save settings for each instrument](docs/studio.md#instrument-profiles), [load a NAM model or cabinet IR](docs/desktop-guide.md#17-try-a-nam-model-or-cabinet-ir) or [match a reference tone](docs/studio.md#match-a-reference-tone).
- **Performance** &ensp; [Loop a phrase with drums](docs/desktop-guide.md#14-loop-a-phrase-with-drums), [switch scenes](docs/desktop-guide.md#18-switch-scenes-within-a-song), [build a setlist](docs/desktop-guide.md#19-build-a-setlist-for-a-performance) or [map a MIDI pedal](docs/desktop-guide.md#21-control-an-effect-with-a-midi-pedal).
- **Apps** &ensp; [Desktop reference](desktop/README.md), [CLAP, VST3 and AUv2 plug-ins](docs/plugins.md), [terminal app and CLI](docs/tui.md).
- **Tools** &ensp; [Compare WAV files and measure performance](docs/lab.md) or [convert local Ampero II Stomp presets](docs/ampero-conversion.md#factory-bank).

## Project and license

RiffLumen uses the [MIT + NO CLAUDE License (MITNC-1.0)](LICENSE). It permits commercial use subject to its terms. Section 2 excludes Anthropic and the other parties defined there. Redistributions must carry the copyright notice, permission notice and Section 2.

Third-party components retain their own licenses. Users supply their own models, IRs and audio. See [dependencies and distribution](docs/dependencies.md).

[Architecture](docs/architecture.md) &emsp; [Contributing](CONTRIBUTING.md) &emsp; [macOS verification](desktop/VERIFICATION.md)
