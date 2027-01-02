<p align="center">
  <img src="docs/screenshots/rifflumen.png" width="80" height="80" alt="">
</p>

<h1 align="center">RiffLumen</h1>

<p align="center">
  <strong>A guitar and bass pedalboard for macOS, built with Rust and GPUI.</strong><br>
  Blend two amps, slow down a backing track and try new tones on the same take.
</p>

<p align="center">
  <a href="https://powerfooi.github.io/RiffLumen/#listen">Listen to 10 presets</a> &emsp;
  <a href="#quick-start">Get the app</a> &emsp;
  <a href="#preview-and-install-preset-packs">Preset packs</a> &emsp;
  <a href="docs/desktop-guide.md">English guide</a> &emsp;
  <a href="docs/desktop-guide.zh-CN.md">中文指南</a>
</p>

![RiffLumen with the Brit 2204 amp selected, two parallel signal paths and shared delay and reverb](docs/screenshots/readme/pedalboard.webp)

**Try this sound.** Load **STRIKE** and [build a second chain](docs/desktop-guide.md#11-add-move-and-replace-effects) with **Compressor → Classic Amp → Chorus** in row **B**. Set the blend to **65% A** and **35% B**. Both paths share the delay and reverb in **POST**. Choose **Save copy** to keep your version.

## Quick start

### RiffLumen 0.4.0 for Apple Silicon

[Download DMG](https://github.com/powerfooI/RiffLumen/releases/download/v0.4.0/RiffLumen-0.4.0-macOS-arm64.dmg) &emsp; [App ZIP](https://github.com/powerfooI/RiffLumen/releases/download/v0.4.0/RiffLumen-0.4.0-macOS-arm64.zip) &emsp; [Release notes and checksums](https://github.com/powerfooI/RiffLumen/releases/tag/v0.4.0)

[Back up your library](https://github.com/powerfooI/RiffLumen/blob/v0.4.0/docs/releases/0.4.0.md#back-up-and-restore) before upgrading. Quit RiffLumen, open the DMG and drag the app to Applications. The DMG and app are signed with Developer ID and notarized by Apple.

### Build 0.4.0 from source

Install [Rust via rustup](https://rustup.rs/), Python 3 and Xcode Command Line Tools, then run these commands in a new directory.

```sh
git clone --branch v0.4.0 --depth 1 https://github.com/powerfooI/RiffLumen.git
cd RiffLumen/desktop
open "$(python3 bundle.py)"
```

### Play your first note

1. Plug your instrument into an audio interface. Turn down your headphones or speakers. Monitoring starts off.
2. On first launch, **Sound check** opens with CLEAN selected. Click **IN** to [select your instrument channel](docs/desktop-guide.md#03-select-an-input-and-an-output) and **OUT** to select your listening pair. Click **Test output** to hear a quiet tone on the left, then the right.
3. Choose **Factory → CLEAN** and press <kbd>Space</kbd> to start monitoring. Allow microphone access when prompted. Play a note, check the **IN** meter and bring the volume up gradually.
4. Select **STRIKE → Brit 2204**, turn on **Pick dynamics** and alternate light and heavy strokes to hear how the amp responds.

[No sound? Check the signal path](docs/desktop-guide.md#22-trace-a-missing-or-unexpected-sound) &emsp; [Keyboard shortcuts](desktop/README.md#shortcuts) &emsp; <kbd>F6</kbd> English &emsp; 简体中文

## Preview and install preset packs

Stop monitoring and playback, then click **▶** next to a factory or local preset. Listen to the built-in plucks or use up to six seconds of a loaded dry reamp take. RiffLumen matches listening levels while keeping your current edits intact.

**Optional download** &emsp; [99 unofficial Ampero II Stomp recreations (ZIP)](https://github.com/powerfooI/RiffLumen/releases/download/v0.4.0/RiffLumen-Ampero-II-Stomp-99-Unofficial-v0.4.0.zip). We made these hobbyist approximations with RiffLumen effects. Only A00-1 has been compared with hardware. Hotone has no affiliation with this project.

1. Open **Library → Presets → Packs → Import ZIP**. Select the ZIP without extracting it and confirm the count. Filter by instrument or style, or type a name.
2. Choose a preset to compare it with the current board. Press <kbd>Tab</kbd> to switch between A and B in sync and <kbd>←</kbd> or <kbd>→</kbd> to change candidates. **Use B as next A** pins your choice for another comparison.
3. Click **★** to save a favorite, **Load B** to apply the sound or <kbd>Esc</kbd> to close the preview. Choose **Save copy** to keep a personal version.

![Preset packs comparing STRIKE with Sweet Dream on the same reference plucks, with instrument and style filters](docs/screenshots/readme/packs.webp)

[Manage packs and check ZIP requirements](https://github.com/powerfooI/RiffLumen/blob/v0.4.0/desktop/README.md#import-and-preview-preset-packs). Updating or removing a pack backs up the old folder. Managed presets leave existing MIDI program numbers unchanged.

## Tune a guitar or bass

Press <kbd>T</kbd> to [open the tuner](docs/desktop-guide.md#05-tune-one-string-at-a-time). It reads the dry input before the effects and mutes the app output. Press <kbd>T</kbd> again to return to the pedalboard with your previous mute setting.

![Full-panel tuner locked to the fifth string in Standard tuning, reading A2 at 110 Hz with the output muted](docs/screenshots/readme/tuner.webp)

**Auto** follows the nearest note. Choose **Standard**, **Drop D**, **DADGAD** or **Bass** and click a string to lock it. For Drop D, press <kbd>6</kbd> to target D2 and <kbd>0</kbd> to return to Auto. Adjust A4 from 430 to 450 Hz or click its value to reset to 440 Hz.

## Practice and record

Press <kbd>J</kbd> and drop a backing track into **Practice**. Drag the playhead to any position or use <kbd>←</kbd> and <kbd>→</kbd> to jump five seconds. Mark the start with <kbd>A</kbd> and the end with <kbd>B</kbd>. Try [looping the passage](docs/desktop-guide.md#12-slow-down-a-difficult-passage) at **75%** speed without changing pitch. Save it in **＋ 1** and enable **＋5% every 3 loops** to work back up to full speed.

![Practice looping from 6 to 18 seconds at 75% speed, with dry and wet playback controls for Take 01](docs/screenshots/readme/practice.webp)

With monitoring on, press <kbd>R</kbd> to start recording and again to finish. **Guitar only** saves dry and wet WAVs. Choose **4 tracks** to include backing and rhythm as separate tracks. Open **Recordings** to listen back or choose **Mix** to balance the tracks and export a WAV.

- **Dry** plays the unprocessed mono input.
- **Wet** plays the stereo sound with the effects you used while recording.
- **Dry through current rig** lets you change amps or pedals as the original performance plays.

You can play **Dry** and **Wet** with monitoring off. Turn it on to run a take through the current rig.

### Turn a new sound into a recording

Choose a sound, then open **Practice → Recordings → Mix** for a take. Click **Render new take** to process the dry performance through your current rig offline. Play **A** for the original and **B** for the new version. Export the mix or separate WAVs. Both versions stay in your library.

## Resume practice and play live

- **Practice → Projects → Continue practice** brings back the last passage, speed, pitch and rig. Open the latest take from the same screen.
- **Recordings → Mix → Versions** groups reamps of the same performance. Star a favorite, add a note or restore its rig.
- **F2** opens **Stage**. Press **F** for full screen and **1–3** to recall scenes. The next song, click and pedal switches stay visible together.

![Stage showing STRIKE, three scenes, the next song, tap tempo and eight pedal switches](docs/screenshots/readme/stage.webp)

## Compare two tones

From the pedalboard, press <kbd>A</kbd> to [compare two rigs](docs/desktop-guide.md#15-compare-two-sounds-at-equal-level). A keeps your first sound. Select B and load another preset. Press <kbd>N</kbd> for **Level match** and <kbd>F7</kbd> to switch sides.

![A/B comparison of STRIKE and CLEAN using reference plucks, with Level match enabled](docs/screenshots/readme/compare.webp)

Level match turns down the louder side for monitoring. Your recordings and saved presets stay unchanged. To compare your own playing, start monitoring, press <kbd>Y</kbd> to load the latest dry take from this session and press Return to play or pause.

### Match a reference recording

In **Compare → Tone Match**, load a dry WAV and the same performance played through the target rig. Choose **EQ only** to [match frequency balance and level](docs/studio.md#match-a-reference-tone). Review the proposed changes before applying them to the selected side.

![Tone Match comparing a dry performance with a reference and proposing four EQ adjustments on B](docs/screenshots/readme/tone-match.webp)

**WAV calibration** also adjusts drive. With a compatible interface, **USB capture** can record the dry and processed signals together. Use the blind listening test to judge a calibration by ear before applying it.

_Screenshots show the desktop app rendered offline with test signals. [Listen to real guitar and bass recordings](https://powerfooi.github.io/RiffLumen/#listen) on the project site._

## Explore RiffLumen

- **Tone** &ensp; [Save settings for each instrument](docs/studio.md#instrument-profiles) or [load a NAM model or cabinet IR](docs/desktop-guide.md#17-try-a-nam-model-or-cabinet-ir).
- **Performance** &ensp; [Loop a phrase with drums](docs/desktop-guide.md#14-loop-a-phrase-with-drums), [switch scenes](docs/desktop-guide.md#18-switch-scenes-within-a-song), [build a setlist](docs/desktop-guide.md#19-build-a-setlist-for-a-performance) or [map a MIDI pedal](docs/desktop-guide.md#21-control-an-effect-with-a-midi-pedal).
- **Apps** &ensp; [Desktop reference](desktop/README.md), [CLAP, VST3 and AUv2 plug-ins](docs/plugins.md), [terminal app and CLI](docs/tui.md).
- **Tools** &ensp; [Compare WAV files and measure performance](docs/lab.md) or [convert local Ampero II Stomp presets](docs/ampero-conversion.md#factory-bank).

## Project and license

RiffLumen uses the [MIT + NO CLAUDE License (MITNC-1.0)](LICENSE). It permits commercial use subject to its terms. Section 2 excludes Anthropic and the other parties defined there. Redistributions must carry the copyright notice, permission notice and Section 2.

Third-party components retain their own licenses. Users supply their own models, IRs and audio. See [dependencies and distribution](docs/dependencies.md).

[Architecture](docs/architecture.md) &emsp; [Contributing](CONTRIBUTING.md) &emsp; [macOS verification](desktop/VERIFICATION.md)
