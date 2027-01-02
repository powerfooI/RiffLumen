<img src="../docs/screenshots/rifflumen.png" width="80" height="80" alt="">

# RiffLumen for macOS

The GPUI desktop client shares its Rust audio engine, session and preset library with the [terminal app](../docs/tui.md). Monitoring starts off. Desktop audio defaults to 48 kHz with a 128-frame buffer. Press **F4** for [studio settings](../docs/studio.md), including global locks, instrument profiles and the audio format. The looper, drums and MIDI mappings share their controls and preset format with the terminal app.

New to RiffLumen? Follow the illustrated desktop guide in [English](../docs/desktop-guide.md) or [简体中文](../docs/desktop-guide.zh-CN.md) to connect an instrument, check levels, save a sound and record a first take.

[![STRIKE with a parallel amp and chorus in the GPUI desktop app](../docs/screenshots/readme/pedalboard.webp)](../docs/desktop-guide.md#02-find-your-way-around)

## Launch

For Apple Silicon, [download the signed and notarized v0.4.0 release](https://github.com/powerfooI/RiffLumen/releases/tag/v0.4.0). [Back up your library before upgrading](https://github.com/powerfooI/RiffLumen/blob/v0.4.0/docs/releases/0.4.0.md#back-up-and-restore).

[Download the optional 99-preset ZIP](https://github.com/powerfooI/RiffLumen/releases/download/v0.4.0/RiffLumen-Ampero-II-Stomp-99-Unofficial-v0.4.0.zip) to try our unofficial Ampero II Stomp recreations. Open **Library → Presets → Packs → Import ZIP** and select the compressed file. These presets use RiffLumen effects and are independent of Hotone.

To build from source on macOS, install the Rust toolchain specified in the repository, Python 3 and Xcode Command Line Tools. Run these commands from the repository root.

```sh
python3 desktop/bundle.py
open desktop/target/bundles/RiffLumen.app
```

The script builds the macOS app icon from the [RL mark](crates/rifflumen-ui/assets/RiffLumen.svg), signs the app locally and verifies the signature. It leaves installation and notarization to the developer. Allow microphone access when macOS asks to open your audio interface.

To try a separate library without changing your usual session, launch the same app with a temporary home.

```sh
open -n desktop/target/bundles/RiffLumen.app --args --home "$(mktemp -d)" --lang en --factory 5
```

Use `--lang zh` for Simplified Chinese. Factory numbers run from 1 to 10. A fresh library opens Sound check with CLEAN selected. On subsequent launches the app restores the last session. Both clients use the same library by default. Close one before switching to the other so the next client can save the session.

## Play and tune

![Audio input with the selected device and CH 01 highlighted](../docs/screenshots/desktop/en-io.webp)

**F4 → Sound check** shows a suggested device format and checks your input. With monitoring stopped, turn down your headphones and click **Test output**. Two quiet signals play in order, left then right. An unpaired channel gets one. Start monitoring and choose **Measure 3 s**. If the current channel is silent, you can select a detected channel and measure again. Reduce interface gain if the input approaches clipping.

Each device appears once. Click a channel to select it immediately. From the keyboard, use **↑ ↓** for the device and **← →** for the channel. **Return** applies the selection. **Esc** or a click outside cancels it. Input channels appear individually in green. Output pairs appear in blue, with an unpaired last channel shown on its own.

1. Click **IN** and choose the input carrying your instrument. Click **OUT** and choose the channel pair connected to your headphones or speakers. Lower the listening level before enabling monitoring.
2. Press **Space** to start. Check the IN meter while playing a single string.
3. Press **T** to open the tuner. The app mutes its output and measures the dry input. **M** toggles mute. Direct monitoring on an audio interface can still be audible.
4. **Auto** follows the nearest chromatic note. To lock a target, choose Standard, Drop D, DADGAD or Bass and click a string or press its number. Press **0** to return to Auto. The buttons beside A4 adjust the reference from 430 to 450 Hz. Click the value to reset to 440 Hz.
5. Mute the other strings and let one note ring. Negative cents mean flat and positive cents mean sharp. The note turns green within ±3 cents. Press **T** to return to the selected effect and restore the previous mute setting.

## Continue, compare and perform

**Practice → Projects → Continue practice** cues the last backing and loop with the previous settings. Choose **Relink** if the backing moved. **Latest take** opens the most recent related take. **Dismiss** clears this entry and keeps named projects.

Use **Recordings → Mix → Versions** to browse one performance, add a note and mark favorites. Selecting two versions in sequence assigns them to A and B. **Restore rig** applies the saved board and global locks. Keep referenced NAM and cabinet files in place.

Press **F2** for Stage and **F** to toggle full screen. Select scenes with **1–3**, change songs with **←** or **→**, toggle the click with **K** and tap tempo with **H**. Press **T** twice to tune and return with the previous mute state.

## Check levels and performance

In **F4 → Audio format**, use **Stop & apply** while monitoring. A failed model check keeps the active stream running. After a successful change, check the interface before pressing **Space**. Finish recording and export any loop first.

Click the meters or press **F9**. The arrow beside the meters opens a menu with level diagnostics, audio format and latency settings. The footer shows raw **IN**, **OUT** before the limiter, **POST** after it and **GR** for gain reduction. The performance panel shows the processing budget per block, recent and maximum DSP time, both callback P99 times, queue fill and XRUN counts. The three counts distinguish queue overflows, underflows and device events. Callback percentiles are sampled only while the panel is open.

**Input trim** changes the signal driving the pedals. **Preset output** changes the level saved with the preset. **Master** adjusts listening volume independently. With monitoring on and bypass off, press **G** and play at your usual strength for three seconds. Review the suggestions, apply one and measure again. Input trim can change the tone. Preset gain edits support undo. When input trim is locked, the input slider and **Set input** change the live lock. Save that value in the instrument profile.

## Switch guitars

From the board, open **F4 → Instruments**. **Save new** stores the current trim, four-band input EQ and active locks. Adjust the EQ while playing, then check the guitar name on the right before choosing **Update input & EQ**. A library can hold up to 32 profiles.

Click a name to inspect the profile. Click **Load** beside it to switch. **Keep tone** leaves the board in place. **Link current** follows the saved version of a factory or local preset. **Save chain** captures a separate copy of the whole board, including unsaved changes. Both choices can coexist. Use **On recall** to select which one loads.

See the illustrated walkthrough in [English](../docs/desktop-guide.md#09-save-input-and-eq-for-each-guitar) or [简体中文](../docs/desktop-guide.zh-CN.md#09-为每把琴保存输入和-eq), or read the [profile reference](../docs/studio.md#instrument-profiles).

## Practice with a track

1. Choose **Tools → Practice** or press **J**. Select **Backing** to browse the library’s `tracks` folder or press **L** to open a file in place. WAV, MP3, FLAC, Ogg, M4A and AAC are supported. Loading a track while monitoring starts playback when decoding finishes. A failed load leaves the previous track and its loop in place.
2. Click the waveform to cue a passage. Press **A**, move to a later point and press **B**. This enables repeat. **O** switches repeat on or off. **C** clears the boundaries and repeat. You can prepare a passage with monitoring off, then press **Space** and **Return** to play.
3. Drag **Speed** from 25% to 200% and adjust **Pitch** up or down by up to 12 semitones. **Backing** adjusts the track volume.
4. Press **K** to turn the metronome on or off. Tap **H** in time or click the BPM number to enter a tempo from 30 to 300. Set 1 to 16 beats per bar. The click remembers its last nonzero volume. Start monitoring and unmute to hear it.
5. Press **J** to edit the sound, or **T** to tune. Switching panels or presets keeps playback and tempo settings. **F9** opens diagnostics even during practice.

### Save a passage or build speed

Set A and B on a backing track. Each empty **＋** slot remembers the region, speed and pitch for that file path. Recall any of three passages with its number button. **×** removes the bookmark. When looping at least half a second below full speed, click **＋5% every 3 loops** to cue A. Every three passes adds five percentage points up to 100%. Seeking, editing the loop or speed, leaving Practice or starting a recording ends the exercise.

## Record and reamp

Press **R** while monitoring to record. A red **REC** control remains visible across panels. Press **R** again to finish. Stopping monitoring also ends the take. In **Practice**, **Guitar only** saves the mono dry input and stereo processed sound as separate WAV files in the library’s `takes` folder. Click the mode beside **Record** and choose **4 tracks** before recording to include backing and rhythm. Master volume does not affect the recording.

Open **Recordings** (**Takes** in narrow windows) to see the backing track linked at recording start, local date and time, and duration. The backing name also appears for guitar-only takes. Hover for the full names and timestamp. **File** marks the modification time of a file without a recording timestamp. Click the play icon to hear the recorded sound, or the dry input if that’s the only file. Click the name or arrow to expand **Dry**, **Wet**, **Reamp** and **Mix** for a pair. **Mix** opens the mixer for balancing and exporting tracks.

In **Practice**, press **Y** to reamp the latest take from this session. To hear an earlier take through the current rig, expand it and choose **Reamp**. During playback it replaces the live instrument at the start of the chain. Switch presets to compare tones using the same performance. Pause to resume live input. Choose **Dry** or **Wet** to play the original input or recorded effects without reamping. Use **Refresh** after adding files outside the app.

In **Recordings → Mix**, **Render new take** uses the take’s sample rate and current rig, including global locks and instrument EQ. Master, bypass and A/B volume compensation are excluded. The new stereo wet recording includes the effects tail. The dry and optional guide tracks are copied and padded with silence to match its length. Allow disk space for a complete copy. Press Esc during rendering to cancel. Use **Play A** for the source wet track and **Play B** for the new one. The mixer opens the new version with Wet enabled and Dry muted. Check the Wet fader before export. Stems preserve pre-fader levels.

## Loop a phrase with drums

Press **U** to open the looper. Start monitoring with **Space**. Keep monitoring on until you export the phrase. Stopping monitoring or replacing the audio stream clears the loop.

1. Before recording, press **F** to choose the source. A dry loop follows changes to your effects as it plays. A wet loop keeps the sound you recorded.
2. Set the tempo with **←** and **→** or tap **H**. **K** toggles the click. Press **D** to cycle through Off, Rock, Dance and Funk. The grid shows the pattern for kick, snare and hi-hat. The drums and click share the Practice clock. The loop excludes both and the backing track.
3. Press **Return** to record, then **Return** to close the phrase and play it. **I** enables bar sync so both actions wait for a downbeat. Recording stops automatically at 30 seconds. Changing tempo leaves an existing phrase at its original speed.
4. During forward playback at normal speed, press **Return** to overdub one lap. **Y** cancels an unfinished overdub or toggles the last completed layer. **Z** reverses playback and **O** switches to half speed.
5. Press **P** to stop the loop. Press **W** to export a stereo WAV at the original speed and direction to the library’s `takes` folder. **Return** resumes playback. **Delete** asks for confirmation before clearing the phrase.

## Assign a MIDI controller

1. Press **F5** or choose **••• → MIDI** beside Looper. Input starts disconnected. Choose a port to listen on all channels. Use **Refresh** if you plugged in the controller after opening the panel. Choose **Disconnected** to stop receiving messages.
2. Choose an effect and select its switch or a parameter. For a scene, choose a stored scene under **Scene switches**. Press **Z** on this panel and move a controller. Press **Esc** to cancel learning. You can also use **Set CC…** to enter a number from 0 to 119 without a device.
3. For a continuous parameter, set **Current value** to the desired minimum and click **Heel**. Repeat for **Toe** at the other end of the pedal travel. **Unassign** removes the selected mapping. Save the preset to keep the changes.

A footswitch press starts at 64 and a value below 64 releases it. In **Looper**, unassigned CC 90, 91 and 92 control record, stop and undo. In **Setlist** or **Stage**, CC 93 and 94 select the previous and next songs. Preset mappings take priority over these shortcuts.

Program Change uses raw MIDI numbers. Programs 0–9 select factory sounds, 10–13 select plugin slots U01–U04 and 14 onward select personal files in `presets` sorted by path. Managed packs do not occupy MIDI numbers. Use slots for stable numbers when the file list changes.

## Find a sound or recording

Use the **Library** menu to choose **Presets**, **NAM models**, **Cabinet IRs**, **Backing tracks** or **Recordings**. **Factory** contains built-in presets. **Local** shows files in the selected category. Click the star on any row to add or remove a favorite without loading it. **★** and **Recent** are filtered by category.

Press **⌘F** to search the current tab. Enter words from the filename or a subfolder in any order. Press Return to open the first result, or Esc to clear the search. The library indexes files in the background. Use **↻** after adding, moving or deleting files in Finder.

## Import and preview preset packs

Open **Library → Presets → Packs → Import ZIP**. Review the name and count, then confirm. Use the same folder name to update a pack, or the same ZIP stem for a flat archive. Updates and removals move the old folder into a unique directory under `Pack Backups` in your library. The installed files live under `presets/.rifflumen-packs`. Choose **Save copy** to keep edits independent of the pack.

- Use a standard ZIP with up to 512 self-contained RiffLumen preset JSON files, either all at the root or in one folder. Plain text and Markdown notes are allowed. The limits are 256 KiB per file and 16 MiB each for the archive and its expanded contents. ZIP64, links, external files and hardware preset formats are unsupported.
- Choose a pack and combine instrument, style and text filters. Instrument and style are estimates based on the preset name and active effects.
- Stop monitoring and playback. Click **▶** beside a preset for an output-only loop. In Packs, clicking the name prepares a comparison without playing it. **A** starts as the current board, including edits. **B** is the candidate. **Use B as next A** pins it for the next selection. Choose **Load B** to recall it. Outside Packs, clicking a name still loads it.
- **←** and **→** step through filtered results, **Tab** switches sides in sync, **★** toggles a favorite and **Esc** closes the preview. Closing clears the pin. A silent or unavailable A leaves B playable on its own.
- Both sides use the first six seconds or less of a loaded dry reamp take, otherwise two seconds of reference plucks. The loop includes a half-second tail. Loudness matching only attenuates, with a target of −21 LUFS or lower and at least 3 dB peak headroom. The output pair, master and mute apply. Preview leaves the editor, history, playback position and saved levels intact.

## Edit a sound

Click a preset in the library. The star beside its title toggles the current preset's favorite status. Path A and path B run in parallel when B contains effects. Adjust their blend above the chain. POST processes the merged result.

Click **+** to open the effect bank. Click a choice to append it, or drag it onto a slot to insert it. Drag existing effects between paths. Drop on **+** to place one at the end. If a row extends beyond the window, scroll it horizontally.

Right-click an effect or use **•••** in the inspector. **Duplicate** inserts the copy immediately after the selected effect and clears its controller assignments. **Replace** keeps the slot and bypass state and loads the new effect with its default settings. Drop on a highlighted gap to insert between effects. Click a pedal's light to toggle it.

Drag a knob vertically or scroll over it for small changes. Each drag takes one undo step. Double-click a knob to restore its default. **••• → Reset** restores the selected effect's parameters. Click the number below a knob to enter an integer within the displayed range. Type **OFF** to disable a filter where offered. Select a cabinet, mic or mode from its menu. Binary parameters use switches.

## Add a NAM model or cabinet IR

1. Select a pedal on the path you want to edit. In **Library**, choose **NAM models** or **Cabinet IRs**. You can also choose a file effect from the **+** bank or the **Replace** menu. Click an existing file pedal's filename to change its file.
2. Select a local entry or click **Import…** below the signal chain. Import validates a `.nam` model or a `.wav` impulse response and copies it to `models` or `cabs`. An existing file with the same name is protected. Importing or selecting a file leaves the playing sound unchanged.
3. Check the path and position. The arrows move the target within that path. A gold bar marks an insertion point. An outlined pedal marks a replacement. Use **Insert instead** or **Replace instead** to change the operation. A replacement preserves the pedal's bypass state.
4. To compare the candidate, start monitoring, enable the target pedal and turn off mute and bypass. Click **Audition**. Press Esc to restore the original sound, or Return to keep the new one. **M** toggles mute while listening. **Space** stops monitoring and cancels the audition.
5. To skip the audition, click **Apply**. Both Apply and Keep create a single undo step when the sound changes. If preparation fails, the current preset and its history stay intact. Save the preset to keep the new file reference.

## Route two paths

Start with **DUAL** or add an effect to path B. Each path can use a different amp and cabinet. Press **W** to open **Parallel routing**.

- **Shared from A** places the first few pedals of A before the split so they feed both paths. The diagram shows which pedals remain on A.
- With **Crossover** off, both paths receive the full signal. Switch it on to send lows to A and highs to B. Drag the slider or click the number to enter a frequency in Hz.
- **B mix** sets B's share. Adjust level, pan, delay and polarity separately for each return. Delay is entered in samples and displayed in milliseconds as well.
- The left **Move merge** arrow moves the last unshared pedal on A to the start of POST. The right arrow moves the first POST pedal back to A. POST processes the combined sound.

The diagram follows your edits. Press **Apply** to hear the entire change and **⌘Z** to undo it in one step. Esc or leaving the panel discards unapplied changes. Apply changes before saving a preset.

## Compare complete tones

1. Select your first preset, then choose **••• → Compare A/B** beside Save copy or press **A** from the pedalboard. A keeps the current sound. B starts as an editable copy. Each side has a complete pedalboard, its own parallel paths, save point and undo history.
2. Choose a second preset from the library while B is selected. Click either card, use the left and right arrows or press Tab to switch. Press Esc to edit the selected side. **F7** switches sides from the pedalboard or during practice without restarting playback.
3. To hear both sounds on the same performance, click **Dry takes** and choose a `-dry.wav` recording. **Y** loads the last dry take recorded during this session. Start monitoring, press Return to play or pause and use **O** to loop. A wet recording opens in Practice as a backing track.
4. Turn on **Level match** with **N**. The two estimates use the same two-second reference plucks, or up to the first six seconds of a loaded dry take at its original speed and pitch. A short or silent passage can leave the estimate blank. Analysis runs in the background and the previous trim stays in place until the new results arrive.
5. Use **End A/B** or **C** to end the comparison. Confirming discards the other side and any unsaved edits on it. Save any sounds you want to keep before closing the app. Only the active side is restored at the next launch.

Matching attenuates the louder side toward the quieter one. If matching remains on after a comparison, a single sound above −21 LUFS is attenuated toward that reference. Attenuation is limited to 60 dB. This affects the monitored instrument and leaves saved settings, recordings, backing audio and offline renders unchanged. Bypass suspends the correction.

## Recall scenes

Choose **••• → Scenes** beside Save copy or press **V**. When all three slots are empty, **Create trio** (D) makes a starting bank from the current sound. Clean lowers input trim and bypasses drive and time effects. Rhythm keeps the current settings. Lead raises input trim and enables the existing time effects. You can also store the current settings in an individual empty slot.

- Click a card or press **1**, **2** or **3** on this page to recall a scene. **F10–F12** also work on other pages. Some keyboards require Fn.
- Use **V** or Esc to return to the pedalboard and edit the sound. Reopen Scenes, select a destination with the arrow keys and press **W** to store the settings. Replacing an occupied scene and clearing one with Delete both ask for confirmation. Use **⌘Z** to undo a change. Save the preset to keep its scenes.
- Each scene stores input trim, preset output, parallel blend, pedal switches and parameters. All three share the same routing, asset files and controller assignments. The colored segments show enabled effects in chain order.
- **P** toggles **Effect trails**. During a preset change or a scene change that replaces a live delay or reverb, the outgoing effect can decay for up to eight seconds. An active A/B comparison isolates the two sounds. End the comparison to hear trails between sounds.

## Build a setlist

Choose **••• → Setlist** beside Save copy or press **D** from the pedalboard. Choose a preset in the library and click **Add current** or press **W**. Each entry captures the complete sound, including unsaved edits and scenes. It references the original NAM and IR files, so keep those files available. The setlist is stored with the session and holds up to 24 entries or 1 MiB.

- Click a row or use ↑ and ↓ to select it. The green dot marks a snapshot matching the current sound. You can inspect and reorder entries while the current sound keeps playing.
- Use the **Up** and **Down** buttons or ← and → to reorder the selection. Delete asks before removing an entry and leaves its source preset intact.
- Choose **Load** or press Return to recall a snapshot. **Page Up** and **Page Down** load the previous or next entry and wrap at the ends. If a file cannot be loaded, the active sound and the selection stay in place.

## Save a preset

**Save copy** creates a numbered preset. For example, saving STRIKE 01 creates STRIKE 02 if that number is free. The arrow beside **Save copy** opens the save options and plugin slots.

- **Save as** saves your current settings under a new name. Choose an unused name with letters, numbers, spaces, underscores or hyphens.
- **Rename** changes a local preset's name and keeps its favorites and unsaved edits. Use **Overwrite** separately to write the edits.
- **Overwrite** asks for confirmation before replacing a modified local preset. If the original has changed on disk or disappeared, save a new copy.

Factory presets support **Save copy** and **Save as**. Press Return to confirm an entry or Esc to cancel. The preset's source is stored with the session so that two sounds with the same title can have different favorites.

## Store a sound for the plugin

Press **⌘P** or choose **Plugin slots…** from the arrow beside **Save copy**. Choose **Write here** for an empty slot from U01 to U04. Use **Replace…** and confirm before overwriting a slot. **Refresh** reads the slots again. An unreadable slot is locked until its preset and external files are available.

Writing a slot leaves the current preset and its unsaved changes intact. **Load** recalls the slot into the desktop editor. Use **Save as** to make a separate library preset. The plugin and desktop app must use the same library to share slots.

## Shortcuts

| Shortcut | Action |
| --- | --- |
| F1 or ? | Show the keyboard guide |
| F2 | Open or leave Stage |
| F4 | Open Studio settings for global locks, instruments and audio format |
| U | Open Looper and drums |
| F5 | Open MIDI |
| Return in Looper | Record, play or overdub |
| P in Looper | Stop the loop |
| Y in Looper | Undo or redo a layer |
| W in Looper | Export the stopped loop |
| D in Looper | Cycle drum patterns |
| Z in MIDI | Start or cancel CC learning |
| ⌘F | Search the current library tab |
| W on the pedalboard | Open parallel routing |
| A on the pedalboard | Open comparison |
| F7 | Switch sides |
| N or F8 | Toggle monitor loudness matching |
| Tab in comparison | Switch sides |
| C in comparison | Keep the selected side |
| Return in comparison | Play or pause |
| O in comparison | Toggle repeat |
| Y in comparison | Load the latest dry take |
| V | Open Scenes |
| F10–F12 | Recall a scene |
| D in Scenes | Create a trio |
| P in Scenes | Toggle effect trails |
| 1–3 in Scenes | Recall a scene |
| W in Scenes | Store settings |
| D on the pedalboard | Open Setlist |
| W in Setlist | Append the current sound |
| Return in Setlist | Load the selected entry |
| Page Up in Setlist | Load the previous entry |
| Page Down in Setlist | Load the next entry |
| ⌘P | Open plugin user slots |
| Space | Start or stop monitoring |
| T | Toggle the tuner |
| J | Show or hide Practice |
| L | Open a backing track |
| F9 or H outside Practice | Show or hide diagnostics |
| G in diagnostics | Measure input and preset levels |
| R | Start or finish recording |
| K in Practice | Toggle the metronome |
| H in Practice | Tap tempo |
| Return in Practice | Play or pause |
| Y in Practice | Reamp the latest take |
| `[` in Practice | Jump back five seconds |
| `]` in Practice | Jump forward five seconds |
| A in Practice | Set loop start |
| B in Practice | Set loop end |
| O in Practice | Toggle repeat |
| C in Practice | Clear the region |
| M | Toggle mute |
| B outside Practice | Toggle bypass |
| − or + | Adjust monitor gain by 1 dB |
| Return | Toggle the selected effect |
| Delete | Remove the selected effect |
| ⌘Z | Undo |
| ⇧⌘Z | Redo |
| ⌘D | Duplicate the selected effect |
| ⌘S | Save a new numbered copy |
| ⇧⌘S | Save under a new name |
| Esc | Dismiss a menu or dialog, close the effect bank or return to the pedalboard |
| F6 | Switch between English and Simplified Chinese |

## Component gallery

The [rifflumen-ui library](crates/rifflumen-ui/README.md) includes an interactive gallery with local demo values. It runs independently of the audio engine.

```sh
python3 desktop/bundle.py --gallery
open "desktop/target/bundles/RiffLumen UI.app"
```

## Development

From the repository root, run `cargo check-gpui` for a quick check, `cargo build-gpui` to build the app binary, or `cargo play-gpui` to build and launch it. The latter two use the [play profile](../CONTRIBUTING.md#fast-development-loop) and reuse `desktop/target/play`. Use the signed app described under [Launch](#launch) to verify the packaged app and microphone permissions.

The desktop client has its own Cargo workspace and lockfile to keep GPUI out of the terminal and plugin builds. Run these checks from the repository root.

```sh
cargo fmt --all --manifest-path desktop/Cargo.toml --check
cargo clippy --workspace --locked --manifest-path desktop/Cargo.toml --all-features --all-targets -- -D warnings
cargo test --workspace --locked --manifest-path desktop/Cargo.toml --all-features
```

To exercise the macOS input path, run the optional test that creates a temporary virtual CoreMIDI source and sends messages to the desktop client.

```sh
cargo test --manifest-path desktop/Cargo.toml --locked -p rifflumen-desktop virtual_midi_source -- --ignored
```

For the shared engine tests, see [local checks](../CONTRIBUTING.md#local-checks).

Use the [macOS verification guide](VERIFICATION.md) to profile the desktop, check a local ZIP and test physical audio and MIDI devices.
