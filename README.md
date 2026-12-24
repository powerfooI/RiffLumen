<p align="center">
  <img src="docs/screenshots/rifflumen.png" width="120" height="120" alt="">
</p>

<h1 align="center">RiffLumen</h1>

<p align="center">
  <strong>A guitar and bass pedalboard for macOS, built with Rust and GPUI.</strong>
</p>

<p align="center">
  <a href="#quick-start">Quick start</a> &emsp;
  <a href="docs/desktop-guide.md">Desktop guide</a> &emsp;
  <a href="docs/desktop-guide.zh-CN.md">桌面版使用手册</a> &emsp;
  <a href="desktop/README.md">Desktop reference</a>
</p>

[![RiffLumen on macOS showing the STRIKE signal chain, Brit 2204 amp controls and live input and output meters](docs/screenshots/desktop/en-board.webp)](docs/desktop-guide.md#02-find-your-way-around)

Start with one of ten factory presets, plug in your own NAM amp model or cabinet impulse response, and save a sound for each instrument. Record dry and processed takes together, then compare different rigs on the same performance. Everything runs locally.

## Quick start

On a Mac with [Rust via rustup](https://rustup.rs/), Python 3 and the Xcode Command Line Tools, run these commands from the repository root. The first build downloads dependencies and creates a locally signed app.

```sh
python3 desktop/bundle.py
open desktop/target/bundles/RiffLumen.app
```

1. **Connect your guitar or bass.** Plug into your audio interface, connect headphones or speakers and turn the listening volume down. Monitoring starts off.
2. **Choose the channels.** Click **IN** and select the channel carrying your instrument. Click **OUT** and choose the output pair you listen to. [See the device picker](docs/desktop-guide.md#03-select-an-input-and-an-output).
3. **Play a note.** Choose **Factory → CLEAN**, then click **Monitor** or press **Space**. Allow microphone access when prompted. Check the **IN** meter and raise the volume gradually. Press **T** to tune.
4. **Make it yours.** Select an effect to adjust its controls. Click its indicator to hear the difference. Use **Save copy** to keep the result.

Press **F6** to switch between English and Simplified Chinese. For help getting sound, follow the [signal checks](docs/desktop-guide.md#22-trace-a-missing-or-unexpected-sound).

## Explore the pedalboard

<table>
  <tr>
    <td width="50%" valign="top">
      <a href="docs/desktop-guide.md#11-add-move-and-replace-effects"><img src="docs/screenshots/desktop/en-bank.webp" width="100%" alt="Effect bank open below the signal chain"></a>
      <strong>Build a signal chain</strong><br>
      Drag effects into A or B, blend the two paths, then add delay or reverb to the shared POST section.
    </td>
    <td width="50%" valign="top">
      <a href="docs/desktop-guide.md#09-save-input-and-eq-for-each-guitar"><img src="docs/screenshots/desktop/en-profile09.webp" width="100%" alt="Instrument profiles and four-band input EQ"></a>
      <strong>Switch instruments</strong><br>
      Open <strong>F4 → Instruments</strong> to save input trim and EQ for each guitar or bass. Recall a favorite preset or a private chain with it.
    </td>
  </tr>
  <tr>
    <td valign="top">
      <a href="docs/desktop-guide.md#12-slow-down-a-difficult-passage"><img src="docs/screenshots/desktop/en-region.webp" width="100%" alt="Practice waveform with a passage marked for repeat"></a>
      <strong>Practice a passage</strong><br>
      Press <strong>J</strong> to open Practice. Mark a loop with <strong>A</strong> and <strong>B</strong>, slow it down without changing pitch, and record with <strong>R</strong>.
    </td>
    <td valign="top">
      <a href="docs/desktop-guide.md#15-compare-two-sounds-at-equal-level"><img src="docs/screenshots/desktop/en-ab.webp" width="100%" alt="CLEAN and CRUNCH side by side with level matching enabled"></a>
      <strong>Compare two sounds</strong><br>
      Open <strong>A/B</strong> to compare rigs at matched listening levels. Replay a dry take to hear how each rig handles the same notes.
    </td>
  </tr>
</table>

The screenshots use a test signal and example device names. The [illustrated guide](docs/desktop-guide.md) also covers the [looper and drums](docs/desktop-guide.md#14-loop-a-phrase-with-drums), [scenes](docs/desktop-guide.md#18-switch-scenes-within-a-song), [setlists](docs/desktop-guide.md#19-build-a-setlist-for-a-performance) and [MIDI control](docs/desktop-guide.md#21-control-an-effect-with-a-midi-pedal).

## More ways to use RiffLumen

- [DAW plug-ins](docs/plugins.md) for CLAP, VST3 and AUv2 hosts
- [Terminal app (TUI) and command line](docs/tui.md)
- [RiffLumen Lab](docs/lab.md) for WAV comparisons and performance measurements
- [Preset conversion](docs/ampero-conversion.md#factory-bank) for local Ampero II Stomp files

## Project and license

RiffLumen uses the [MIT + NO CLAUDE License (MITNC-1.0)](LICENSE). It permits commercial use subject to its terms. Section 2 excludes Anthropic and the other parties defined there. Redistributions must carry the copyright notice, permission notice and Section 2.

Third-party components retain their own licenses. Users supply their own models, IRs and audio. See [dependencies and distribution](docs/dependencies.md).

[Architecture](docs/architecture.md) &emsp; [Contributing](CONTRIBUTING.md) &emsp; [macOS verification](desktop/VERIFICATION.md)
