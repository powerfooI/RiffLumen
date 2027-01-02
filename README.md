<p align="center">
  <img src="docs/screenshots/rifflumen.png" width="80" height="80" alt="">
</p>

<h1 align="center">RiffLumen</h1>

<p align="center">
  <strong>A guitar and bass pedalboard for Mac</strong><br>
  Blend two amps, slow down a backing track and try different tones on the same take.
</p>

<p align="center">
  <a href="https://github.com/powerfooI/RiffLumen/releases/download/v0.4.0/RiffLumen-0.4.0-macOS-arm64.dmg"><strong>Download for Apple silicon</strong></a> &emsp;
  <a href="https://powerfooi.github.io/RiffLumen/#listen">Hear&nbsp;10&nbsp;presets</a>
</p>

![RiffLumen with the Brit 2204 amp selected, two parallel signal paths and shared delay and reverb](docs/screenshots/readme/pedalboard.webp)

## Quick start

Upgrading? Quit the app and back up your library first. Drag **RiffLumen** from the **0.4.0** DMG to **Applications**.

1. **Connect.** Lower your listening volume. Plug your guitar or bass into an audio interface and open RiffLumen.
2. **Sound check.** Choose your instrument channel under **IN** and your headphones or speakers under **OUT**. Click **Test output** to hear a quiet tone on each side.
3. **Play.** With **CLEAN** selected, press <kbd>Space</kbd> to start monitoring. Allow microphone access when prompted. Play a note, watch the input meter and raise the volume slowly.

Read the guide in [English](docs/desktop-guide.md) or [简体中文](docs/desktop-guide.zh-CN.md). Press <kbd>F6</kbd> to change the app language.

<details>
<summary>Tune your instrument</summary>

Press <kbd>T</kbd> to mute the app and tune from the dry input. **Auto** follows the nearest note. To lock onto a string, choose **Standard**, **Drop D**, **DADGAD** or **Bass**, then click the string.

![Tuner locked to the fifth string in Standard tuning, reading A2 at 110 Hz with the output muted](docs/screenshots/readme/tuner.webp)

In Drop D, press <kbd>6</kbd> to target D2 and <kbd>0</kbd> to return to Auto. Press <kbd>T</kbd> again to restore the previous mute setting.

</details>

<details>
<summary>Blend two amps with STRIKE</summary>

To recreate the opening screenshot, load **STRIKE** and add **Compressor → Classic Amp → Chorus** to row **B**. Blend **65% A** and **35% B**. Both paths share the delay and reverb in **POST**.

Select **Brit 2204**, turn on **Pick dynamics** and alternate light and heavy strokes to hear how the amp responds. Choose **Save copy** to keep your version.

</details>

<details>
<summary>Preview and install preset packs</summary>

Stop monitoring and playback, then click **▶** next to a factory or local preset. Listen to the built-in plucks or use up to six seconds of a loaded dry reamp take. RiffLumen matches listening levels while keeping your current edits intact.

You can also [download 99 unofficial Ampero II Stomp presets (ZIP)](https://github.com/powerfooI/RiffLumen/releases/download/v0.4.0/RiffLumen-Ampero-II-Stomp-99-Unofficial-v0.4.0.zip). We made these hobbyist approximations with RiffLumen effects. Only A00-1 has been compared with hardware. Hotone has no affiliation with this project.

1. Open **Library → Presets → Packs → Import ZIP**. Select the ZIP without extracting it and confirm the count. Filter by instrument or style, or type a name.
2. Choose a preset to compare it with the current board. Press <kbd>Tab</kbd> to switch between A and B in sync and <kbd>←</kbd> or <kbd>→</kbd> to change candidates. **Use B as next A** pins your choice for another comparison.
3. Click **★** to save a favorite, **Load B** to apply the sound or <kbd>Esc</kbd> to close the preview. Choose **Save copy** to keep a personal version.

![Preset packs comparing STRIKE with Sweet Dream on the same reference plucks, with instrument and style filters](docs/screenshots/readme/packs.webp)

[Manage packs and check ZIP requirements](https://github.com/powerfooI/RiffLumen/blob/v0.4.0/desktop/README.md#import-and-preview-preset-packs). Updating or removing a pack backs up the old folder. Managed presets leave existing MIDI program numbers unchanged.

</details>

## Practice and record

Press <kbd>J</kbd> to open **Practice** and drop in a backing track. Mark a passage with <kbd>A</kbd> and <kbd>B</kbd>. Start at **75%** speed without changing pitch, then enable **＋5% every 3 loops** to work back up to full speed.

![Practice looping from 6 to 18 seconds at 75% speed, with dry and wet playback controls for Take 01](docs/screenshots/readme/practice.webp)

With monitoring on, press <kbd>R</kbd> to record and again to stop. **Guitar only** saves your input (**Dry**) and the sound through your effects (**Wet**) as separate WAV files. Choose **4 tracks** before recording to include the backing track and rhythm.

<details>
<summary>Resume practice and play live</summary>

- **Practice → Projects → Continue practice** brings back the last passage, speed, pitch and rig. Open the latest take from the same screen.
- **Recordings → Mix → Versions** groups reamps of the same performance. Star a favorite, add a note or restore its rig.
- **F2** opens **Stage**. Press **F** for full screen and **1–3** to recall scenes. The next song, click and pedal switches stay visible together.

![Stage showing STRIKE, three scenes, the next song, tap tempo and eight pedal switches](docs/screenshots/readme/stage.webp)

</details>

## Compare tones on the same take

Press <kbd>A</kbd> on the pedalboard to open **Compare**. Side A keeps your current sound. Load another preset on side B, then press <kbd>Y</kbd> to load the latest dry take from this session. With monitoring on, press <kbd>Return</kbd> to play or pause.

![A/B comparison of STRIKE and CLEAN using reference plucks, with Level match enabled](docs/screenshots/readme/compare.webp)

Press <kbd>N</kbd> for **Level match** and <kbd>F7</kbd> to switch sides. Level matching turns down the louder side while you listen. Your presets and recordings stay unchanged.

To save a new recording, open **Practice → Recordings → Mix** and choose **Render new take**. You can export the mix or separate WAVs and keep both versions in your library.

<details>
<summary>Match a reference recording</summary>

In **Compare → Tone Match**, load a dry WAV and the same performance played through the target rig. Choose **EQ only** to match frequency balance and level. Review the proposed changes before applying them to the selected side.

![Tone Match comparing a dry performance with a reference and proposing four EQ adjustments on B](docs/screenshots/readme/tone-match.webp)

**WAV calibration** also adjusts drive. With a compatible interface, **USB capture** can record the dry and processed signals together. Use the blind listening test to judge a calibration by ear.

</details>

_Screenshots show the desktop app rendered offline with test signals._

## Build from source

The macOS app uses Rust and GPUI. Install Rust via rustup, Python 3 and Xcode Command Line Tools. To build version 0.4.0, run these commands in a new directory.

```sh
git clone -b v0.4.0 --depth 1 \
https://github.com/powerfooI/RiffLumen
cd RiffLumen/desktop
open "$(python3 bundle.py)"
```

## Documentation

<details>
<summary>App ZIP, checksums and backups</summary>

The DMG and app are signed with Developer ID and notarized by Apple. The ZIP contains the same app.

- [Download the app ZIP](https://github.com/powerfooI/RiffLumen/releases/download/v0.4.0/RiffLumen-0.4.0-macOS-arm64.zip)
- [0.4.0 release notes and checksums](https://github.com/powerfooI/RiffLumen/releases/tag/v0.4.0)
- [Back up and restore your library](https://github.com/powerfooI/RiffLumen/blob/v0.4.0/docs/releases/0.4.0.md#back-up-and-restore)

</details>

<details>
<summary>Desktop, plug-ins and tools</summary>

| Guide | Topics |
| --- | --- |
| [Desktop](desktop/README.md) | Shortcuts, routing, scenes, setlists and MIDI |
| [Studio](docs/studio.md) | Instrument profiles, NAM models, cabinet IRs and Tone Match |
| [Plug-ins](docs/plugins.md) | CLAP, VST3 and AUv2 |
| [Terminal](docs/tui.md) | Terminal pedalboard and command-line tools |
| [Lab](docs/lab.md) | WAV comparisons and performance measurements |
| [Ampero](docs/ampero-conversion.md) | Local conversion of Ampero II Stomp presets |

</details>

<details>
<summary>Development and distribution</summary>

- [Architecture](docs/architecture.md)
- [Contributing](CONTRIBUTING.md)
- [macOS verification](desktop/VERIFICATION.md)
- [Dependencies and distribution](docs/dependencies.md)

</details>

## License

[MIT + NO CLAUDE License (MITNC-1.0)](LICENSE)

The license permits commercial use subject to its terms. Section 2 excludes Anthropic and the other parties defined there. Redistributions must carry the copyright notice, permission notice and Section 2.

Third-party components retain their own licenses. Users supply their own models, IRs and audio.
