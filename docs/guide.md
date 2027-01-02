<img src="screenshots/rifflumen.png" width="80" height="80" alt="">

# RiffLumen Terminal User Guide

**English** &emsp; [简体中文](guide.zh-CN.md) &emsp; [Terminal quick start](tui.md) &emsp; [Terminal reference](manual.md) &emsp; [Desktop guide](desktop-guide.md)

Start at 01 to play live, 13 to use the plug-in or 14 to process a WAV. Use lowercase letters for shortcuts unless Shift is shown.

| Getting started and editing | Playing, recording and reference |
| --- | --- |
| [01  Start playing](#01-start-playing) | [09  Connect a MIDI controller](#09-connect-a-midi-controller) |
| [02  Set up audio and monitoring](#02-set-up-audio-and-monitoring) | [10  Practice a difficult passage](#10-practice-a-difficult-passage) |
| [03  Find your way around the board](#03-find-your-way-around-the-board) | [11  Record once and compare two rigs](#11-record-once-and-compare-two-rigs) |
| [04  Set levels without losing the tone](#04-set-levels-without-losing-the-tone) | [12  Build a loop with drums](#12-build-a-loop-with-drums) |
| [05  Edit a signal chain](#05-edit-a-signal-chain) | [13  Use RiffLumen in a DAW](#13-use-rifflumen-in-a-daw) |
| [06  Split bass into two paths](#06-split-bass-into-two-paths) | [14  Process a WAV file offline](#14-process-a-wav-file-offline) |
| [07  Save a sound and load models](#07-save-a-sound-and-load-models) | [15  Troubleshoot by following the meters](#15-troubleshoot-by-following-the-meters) |
| [08  Prepare a song for the stage](#08-prepare-a-song-for-the-stage) | [16  Presets and quick controls](#16-presets-and-quick-controls) |

## 01 Start playing

Use the standalone app to play through effects and save presets. To use a plug-in on a recording track, see chapter 13. To process a WAV file without connecting an instrument, go to chapter 14.

### Connect your instrument

1. Lower the headphone or speaker volume. Connect your guitar or bass to an instrument input on your audio interface. Choose **INST** or **Hi-Z** if available.
2. Connect the interface to the computer. Plug headphones into the interface or connect powered monitors to its main outputs.

### Launch RiffLumen

If the `rifflumen` command is installed, run `rifflumen --lang en` in a terminal. On Windows, open PowerShell in the folder containing the executable and run `.\rifflumen.exe --lang en`.

For a source build, install Rust via [rustup](https://rustup.rs/) and the [development tools for your platform](tui.md#quick-start), then run the following command in the project folder.

```sh
cargo run --release --locked -- --lang en
```

### Check your sound

1. On the board, **STOP** means monitoring is off. Check the **IN** and **OUT** devices and channels (chapter 02). Check MASTER before playing. It starts at 0 dB on first use and can recall your last setting.
2. Press `1` for **CLEAN**, then `Space`. When **LIVE** appears, play a chord. Watch the IN meter and raise the listening volume slowly.
3. Try `2` for **CRUNCH** or `6` for **BASS DI**. Press `B` to hear the dry input, then press it again to restore the effects.

> **Finish a session**　Press `Space` to stop monitoring and `Q` on the board to quit. RiffLumen remembers the current board. To keep a named version, press `S` before switching sounds.

## 02 Set up audio and monitoring

The standalone app processes one instrument input and sends a stereo mix to the selected output. Trace the path from the instrument jack to your headphones or speakers.

```text
Instrument  →  Input  →  RiffLumen  →  Output pair  →  Headphones
```

### Select devices and channels on the board

| Select | Keys | What to choose |
| --- | --- | --- |
| Input device | `↑` `↓` | The interface receiving your instrument |
| Input channel | `C` | The channel for the jack you used |
| Output device | `←` `→` | The device feeding your headphones or speakers |
| Output pair | `P` | The pair routed to those outputs |

Use one interface for both input and output when possible. Allow Terminal to access audio input when macOS asks. With monitoring on, pluck a string. The **IN** meter should follow each note.

### Hear only the processed sound

Press `M` while playing. If you still hear amplified notes, turn off direct monitoring on the interface and disable input monitoring on other tracks. Press `M` again. You should now hear a single guitar sound.

### Balance latency and stability

Start at the default **48 kHz and 128 frames**. If audio crackles and XRUN keeps rising, restart with `--buffer 256`. If playback is stable but feels late, try `--buffer 64`. Press `F9` to check performance.

On [Windows](tui.md#windows-x64), real-time audio requires a 64-bit ASIO driver. Install the driver supplied by your interface manufacturer. Choose the same ASIO device for input and output. Stop monitoring or playback before switching devices. The driver may select its own buffer size. For the lowest latency, match `--buffer` to the ASIO control panel where possible.

> **Playing through a DAW**　Choose the device, channels and buffer in the host. Leave standalone monitoring stopped to avoid hearing two copies of the same performance.

## 03 Find your way around the board

The top line shows the monitor status, sample rate and buffer size. The preset name and meters tell you what is loaded and whether audio is passing through.

![The main board with STRIKE selected. The device names beside IN and OUT depend on your system.](screenshots/guide/board-en.png)

### Shape a preset

Press `5` to load **STRIKE**. Select a knob with `Tab` or `Shift+Tab`. Turn it with `[` and `]` or the mouse wheel. `Enter` toggles the selected control. The first three knobs follow the effects in each preset.

| Control | Try this on STRIKE |
| --- | --- |
| **DRIVE** | Lower the amp gain until you can pick out the individual notes in a chord. |
| **TONE** | Adjust the brightness of Green Drive. Listen to the pick attack. |
| **AMBI** | Blend delay and reverb. Press `E` to compare with the ambience off. |
| **MASTER** | Set the listening level with `+` and `-`. Press `M` to mute. |

> **Save a variation**　Turn AMBI from 13% down to 7%. Alternate short notes and sustained chords. Press `S` to save your version or `5` to recall the original.

## 04 Set levels without losing the tone

If every preset sounds quiet, check the listening path. If only one is quiet, balance that preset. Raising the input also changes how hard you hit the amp.

### Find the right control

| Control | What changes | Where to adjust |
| --- | --- | --- |
| Interface gain | Signal before it reaches the computer | On the interface. Back off if hard picking clips. |
| Input | Level driving the first pedal | `X`, select a lane label, then **Input** |
| Level | Output of this preset | `X`, select a lane label, then **Level** |
| MASTER | Instrument, backing and click in the monitor | `+` or `-` in 1 dB steps |
| Headphone or speaker level | Physical listening volume | On the interface or speakers |

### Match a quiet preset to the others

1. Start monitoring. Turn off bypass and play your loudest normal phrase. If the interface clips, lower its input gain before calibrating.
2. Press `G` and play for three seconds. If the input needs correction, press `I` to apply the suggested trim. It aims for a peak near -12 dBFS. Skip this step to keep the existing drive.
3. If you changed Input, press `G` and play again. Once the report appears, press `G` to apply the suggested preset Level or `Esc` to cancel.
4. Compare at the same MASTER setting, then press `S` to save. A preset stores Input and Level. MASTER stays with the session.

> **Read the OUT meter**　The output meter reads before the live limiter. Frequent **CLIP** or **LIMIT** means you should lower the level. A high meter reading with quiet speakers points to the output pair, headphone mix or speaker controls. Check those before adding gain.

## 05 Edit a signal chain

Press `0` for **DUAL**, then `X`. Read each row from left to right. The two amp paths meet at MIX. Delay and Room in POST affect both.

![DUAL with Delay selected in POST. The editor shows its Time, Feedback and Mix above the effect bank.](screenshots/guide/chain-en.png)

### Shorten the echo and add chorus

1. Select **Delay** in POST. From the A lane, press `V` twice to reach POST and `↓` once for Delay. You can also click the card.
2. Select **Time** with `Tab` if needed. Reduce it from 320 ms toward 200 ms with `←`. Hold `Shift` for larger steps. Press `Enter` twice to compare with and without delay.
3. Drag **Chorus** from the bank onto the left half of Delay to insert it before the echo. With the keyboard, select the POST lane heading, press `A`, choose Chorus and press `Enter`.

Move a selected block with `,` or `.`. `Shift+V` sends it to the end of the next lane. `D` removes it. Use `Ctrl+Z` to undo or `Ctrl+Y` to redo.

> **Check the order**　POST should read **Chorus → Delay → Room**. To cancel a drag, press `Esc` or release outside the lanes. Press `S` to save your version.

## 06 Split bass into two paths

Keep the low notes focused and add drive to the upper notes. Start on the board with `6` for **BASS DI**, then press `W`.

![BASS DI at 800 Hz. The compressor is shared, the EQ receives lows and the amp receives highs.](screenshots/guide/routing-en.png)

### Build the split

1. On **Shared A slots**, press `→` once. The display should read **1 / 2**. The compressor now comes before the split.
2. Move down to **Crossover** and press `→` once for **800 Hz**. The low band goes through A’s EQ. The high band goes through B’s Overdrive and Classic Amp.
3. Select **Blend**. Start at **A 70%** and **B 30%**. Increase B while playing the same line, then return toward A if the low end gets thin. Check the level as you blend.

### Read the routing page

With **Full range**, both lanes receive the same signal. With B empty, only A feeds POST. Sharing counts pedals from the start of A. Each return has trim, pan, sample delay and polarity. Leave these at their defaults for this exercise.

> **Compare the split**　Select Crossover and press `Delete` to return to Full range. Press `Ctrl+Z` to restore 800 Hz. On a Mac keyboard, forward Delete may require `Fn+Delete`.

## 07 Save a sound and load models

Save a named version before changing presets. The session remembers where you left off, but a named preset gives you a sound you can recall at any time.

### Save and recall a variation

1. Press `S`. Clear the suggested name with forward `Delete`, or use `Backspace`. Type `Night Lead` and press `Enter`. If the name exists, press `Enter` again only to replace it.
2. Return to the board. Press `1` to change sounds, then `L`. Choose the preset category with `←` or `→`. Press `/` and type `Night`. Select **Night Lead** with the arrows and press `Enter`.
3. For a user slot, press `S` and use `Tab` to choose slot 1 to 4. Press `Enter` to write it. `F2` to `F5` recall the four slots, which are shared with the plug-ins.

### Add your own amp and cabinet

Open `%LOCALAPPDATA%\rifflumen` in File Explorer on a new Windows installation. On macOS, press `Cmd+Shift+G` in Finder and enter `~/.local/share/rifflumen`. Use your custom path if you set one. Press `U` in the library to refresh after copying files.

| Folder | What belongs here |
| --- | --- |
| `presets` | Named RiffLumen presets in JSON |
| `models` | Neural Amp Modeler captures in .nam format |
| `cabs` | Cabinet impulse responses (IRs) in WAV format |
| `tracks` | Backing tracks for Practice |
| `takes` | Recordings and exported loops |

Load **STRIKE**, press `X`, select **Brit 2204** and press `I` to choose a model. Select **V30 4x12** and press `I` for an IR. The model must match the engine sample rate. IRs are resampled automatically. Save under a new name and keep the source files in place.

> **Check the cabinet**　A full-rig capture may already include a speaker and microphone. Toggle the cabinet block with `Enter` and compare. Two cabinets in series can sound unusually dark.

## 08 Prepare a song for the stage

Use scenes for changes within a song. Use a setlist to switch complete rigs between songs.

![STRIKE with three stored scenes. Rhythm is the current sound and the three function keys recall the scenes.](screenshots/guide/scenes-en.png)

### Make verse, chorus and solo sounds

1. On the board, press `5`, then `V`. With all three slots empty, press `D`. Rhythm keeps your current tone. Clean reduces input and turns off drives and time effects. Lead raises input and turns on existing time effects.
2. Press `1`, `2` and `3` on this page to audition the scenes. To edit Lead, recall `3`, press `Esc` and adjust AMBI on the board.
3. Return with `V`. Use the arrows to highlight Lead and press `W` to store the edit. Recalling Lead again before storing would replace your changes. Press `S` to save the preset.
4. Use `F10`, `F11` and `F12` while playing. On the Scenes page, `P` toggles delay and reverb trails. Scenes share the pedal order, routing layout, files and MIDI bindings.

### Build the setlist

Press `D` on the board, then `W` to append the current rig. Select the next preset and press `W` again. Pick a row with `↑` `↓`, move it with `←` `→` and recall it with `Enter`. Use `Page Up` and `Page Down` to step through the list.

> **Before the show**　Check each scene at playing volume. A setlist entry is a snapshot. Append the edited version again if you want it in the list. Quit normally to retain the list.

## 09 Connect a MIDI controller

A footswitch can recall a scene or bypass a pedal. An expression pedal can sweep one or more parameters while you play.

### Choose the input port

Connect your controller first. RiffLumen accepts CC 0 to 119 on all MIDI channels. From the project folder, list the ports, then replace `0` below with your controller’s port number.

```sh
./target/release/rifflumen --midi-list
./target/release/rifflumen --midi 0
```

### Assign a scene footswitch

1. Load a preset with scenes. Press `V`, highlight a stored scene and press `Z`. Step on a momentary switch that sends a MIDI Control Change (CC).
2. Check the CC number on the card. Release and press again to recall the scene. A value of 64 or higher triggers it. A value below 64 rearms it.
3. Use `[` or `]` to choose a free CC manually. `U` on the scene clears that assignment. Save bindings with `S`.

### Set the range of an expression pedal

1. Press `X`, select a block and use `Tab` to choose a parameter. Press `Z` and move the pedal. For a block’s bypass switch, use `Shift+Z` instead.
2. Set the knob to the heel value with the arrows and press `Y`. Set the toe value and press `Shift+Y`. Try a smaller toe value to reverse the sweep.
3. Sweep slowly, check both ends and save. Several parameters can share a CC. Reserve a separate number for each scene. `U` in the chain clears all mappings on the selected block.

> **Program Change**　Raw PC numbers 0 to 9 recall the ten factory presets. PC 10 to 13 recall user slots 1 to 4. A controller that labels programs from 1 may display one higher than the raw number.

## 10 Practice a difficult passage

Start monitoring with `Space`. Press `T` to tune one string at a time, damping the others. Press `T` again to hide the tuner.

![Night Drive runs for eight bars at 100 BPM. At 75% speed you hear 75 BPM at the original pitch.](screenshots/guide/practice-en.png)

### Loop two bars at 75% speed

1. Put `Night Drive.wav` or your own song in `tracks`. Open `L`, select **TRACKS** and press `Enter` on the file. When monitoring is active, playback starts once the track loads. `Enter` pauses or resumes it.
2. In Practice, select **SPEED** with `↑` `↓` and press `←` five times from 100%. Leave **KEY** at 0 to keep the original pitch.
3. Use `[` or `]` to seek in five-second steps, or click the waveform. During playback press `A` on the first beat, then `B` at the start of the third bar. The marked passage repeats.
4. Use `O` to toggle looping or `C` to clear the region. Increase speed in 5% steps as the phrase becomes comfortable.

> **Play to a click**　Press `J` from the board, `K` for the metronome and tap `H` in time. Its tempo is independent of the song’s speed. In Practice, `B` marks the loop end. Return to the board for global bypass.

## 11 Record once and compare two rigs

A dry take lets you hear how two rigs respond to the same picking. Use headphones so the backing track stays out of the instrument input.

![Compare with CRUNCH on A and STRIKE on B. Before you load a dry take the estimate uses a reference pluck.](screenshots/guide/compare-en.png)

### Capture a dry and a wet track

1. With **LIVE** on, press `2` for CRUNCH. Press `R`, play a phrase, let the final chord fade, then press `R` again.
2. Look in `takes` for a mono dry WAV and a stereo wet WAV. The wet file captures the effects. Neither includes the backing, click, monitor mute, MASTER or monitor limiter.

### Reamp the dry take

1. Press `A` on the board to keep CRUNCH on A and work on a copy on B. Press `5` for STRIKE on B. If a pair already exists, save both sides and press `C` in Compare before starting over.
2. In Compare, press `Y` to load the latest dry take. Use `O` to toggle repeat. `Enter` pauses or resumes playback. During reamping, the take replaces live guitar at the chain input.
3. If matching is off, press `N`. Alternate with `Tab` and listen for attack, sustain and echo. Matching affects monitoring only. Save your preferred version before pressing `C` to keep the active side.

> **Keep both versions**　`Esc` leaves the pair available and `F7` switches sides from the board. Save each side separately before quitting. The alternate is temporary.

## 12 Build a loop with drums

The phrase looper records your playing. The A/B region in Practice repeats part of an existing track. Use the looper to build a rhythm part and play over it.

### Choose what the loop remembers

| Before recording | Result |
| --- | --- |
| `U` then `F` to select **Dry** | The recorded phrase follows your current effects. Try switching presets as it repeats. |
| `U` then `F` to select **Wet** | The recorded phrase keeps its original sound. Switch to a lead tone for your live part. |

### Record a two-bar rhythm part

1. Start monitoring, press `U` on the board and choose Wet. Set the tempo with `←` `→`. Press `D` to cycle Rock, Dance, Funk and Off or `K` for a click. Press `I` for bar sync if desired.
2. Press `Enter` to start recording. Play two bars and press `Enter` again to close the loop. With bar sync on, the boundaries wait for a downbeat. The first phrase can be up to 30 seconds.
3. During playback, press `Enter` to overdub one lap. `Y` cancels a pass in progress or toggles the last completed pass. Drums, click and backing stay out of the phrase.
4. Try `Z` for reverse or `O` for half speed. Return to normal forward speed before overdubbing. Changing the tempo leaves the recorded phrase at its original speed.

### Export before you leave

Press `P` to stop the phrase, then `W` to write a stereo WAV to `takes`. The export uses the original direction and speed. Confirm the save message before clearing the phrase with `Delete`.

> **Keep monitoring active**　Stopping the audio stream or replacing the device can discard the in-memory loop. Use `P` to stop the phrase and export it before pressing `Space` or switching interfaces.

## 13 Use RiffLumen in a DAW

To change a guitar sound after recording, keep the dry performance on an audio track and insert RiffLumen as an effect. The recording application, or DAW, controls audio routing and displays the plug-in parameters.

### Insert an effect on a track

1. Install the plug-in format your host supports and rescan if needed. On macOS, RiffLumen supports AUv2, VST3 and CLAP. If building from source, run `python3 tools/bundle.py` and copy the matching bundle from `target/bundles` to your host’s plug-in folder.
2. Create a mono audio track and select the input connected to your instrument. To use an existing recording, place the dry WAV on the track instead.
3. Insert RiffLumen in the track’s effects chain. For live playing, enable input monitoring on this track and keep standalone monitoring off. To audition a recording, start playback.

### Set the sound in the host

| Parameter | How to use it |
| --- | --- |
| Rig | Select a factory sound (1 to 10) or a user slot (11 to 14). |
| Input and Output | Drive the effects with Input. Balance the result with Output, initially -6 dB. |
| Tone, Delay and Room | Adjust brightness, repeats and room sound. |
| Mix and Bypass | Blend in the dry track or switch to the unprocessed sound for comparison. |

### Bring in your own preset

In the standalone app, press `S` and use `Tab` to select User 1. Press `Enter` to save. Insert a new instance of the plug-in and select **Rig 11**. Repeat with User 2 to 4 for Rig 12 to 14.

> **Keep the source files**　After editing a user slot, insert a fresh instance to load the new version. Keep referenced NAM and IR files available when moving the project.

## 14 Process a WAV file offline

Use a recorded guitar or bass part to try several tones without opening an audio device. Each command makes a separate file and leaves the original performance intact.

### Prepare the recording

Choose a mono or stereo WAV containing the dry performance. The examples use a 48 kHz file named `dry.wav` in the project folder. Build the app as described in chapter 01. If the `rifflumen` command is installed, use it in place of `./target/release/rifflumen`.

### Export two versions

Run each command once. The first applies CRUNCH and the second applies DUAL. Listen to the same passage and compare how the notes sit in the stereo field.

```sh
./target/release/rifflumen --factory 2 --stereo --gain -12 \
  --render dry.wav crunch.wav
./target/release/rifflumen --factory 10 --stereo --gain -12 \
  --render dry.wav dual.wav
```

| Option | What it changes |
| --- | --- |
| `--factory 10` | Loads DUAL. The same preset is key `0` on the board. |
| `--stereo` | Retains left and right. Omit this option for mono. |
| `--gain -12` | Lowers the render level by 12 dB. The monitor limiter is inactive. |
| `--rate 44100` | Use this for a 44.1 kHz source. The rate must match the WAV and any NAM model. |

### Check the files

Read the peak printed after each render. If it reaches 0 dBFS or higher, reduce gain and choose a new filename. The renderer writes 32-bit float WAVs with effect tails and refuses to overwrite an existing file.

> **Try your own sound**　Replace `--factory 2` with `--preset "Night Lead.json"` and supply the path to your saved preset. A render without a selected sound starts dry.

## 15 Troubleshoot by following the meters

Start with the monitor level low. Play a few notes and check the board from left to right. Test one change at a time.

| What you observe | What to check next |
| --- | --- |
| **STOP** or no movement at **IN** | Press `Space` for LIVE. Check the cable, gain and input channel `C`. On macOS check microphone permission. On Windows check the ASIO driver. |
| **IN** moves, **OUT** stays low | Unmute with `M` if needed. Compare with `B`. If dry input is clear, check the gate and preset Level. |
| **OUT** moves, speakers stay silent | Check power, cables and the output pair with `P`. Press `J` then `K` to test the click. If it is silent too, check where the selected pair sends audio. |
| Muting barely changes the sound | Listen through one path at a time. Turn off direct monitoring and close any other app monitoring the same input. |
| Sound breaks up or XRUN rises | Press `F9`. Try the same device for input and output. Export any loop, quit and restart with a larger buffer. |
| A model fails to load | Confirm the path and sample rate. Keep the previous sound while you find the missing model or cabinet file. |

```sh
./target/release/rifflumen --buffer 256 --gain -18
```

### Recover your work

On the recovery screen, press `R` to restore the latest checkpoint. `Q` leaves the copy for later and quits. `D` discards it. After restoring, check your output level, then save important work with `S`.

> **What recovery keeps**　The most recent edits may be missing. Recovery does not include recordings, undo history or the other comparison side. If an explicit preset skips the prompt, restart without a preset flag.

## 16 Presets and quick controls

Use the number keys on the main board. Start with the preset closest to your part, then change one control at a time.

| Key | Starting sound | Key | Starting sound |
| --- | --- | --- | --- |
| `1` CLEAN | Clear chord voicings | `6` BASS DI | Parallel clean and driven bass |
| `2` CRUNCH | Edge of breakup | `7` GLASS | Bright chorus and room |
| `3` LEAD | Sustained single notes | `8` HEAVY | Tight, gated rhythm |
| `4` SPACE | Long echoes | `9` SWELL | Tremolo and ambience |
| `5` STRIKE | Driven British stack | `0` DUAL | Two amps in stereo |

### Keys that change with the page

| Key | On the board | On another page |
| --- | --- | --- |
| `A` | Compare two rigs | Chain adds a block. Practice marks the start. |
| `B` | Global bypass | Practice marks the end. |
| `V` | Scenes | Chain selects the next lane. |
| `W` | Parallel routing | Scenes stores, Setlist appends, Looper exports. |
| `D` | Setlist | Chain removes, Scenes creates a trio, Looper changes drums. |
| `H` | Performance | Practice taps the tempo. |
| `U` | Looper | Library refreshes. Chain clears the selected block’s MIDI bindings. |
| `C` | Input channel | Practice clears a region. Compare keeps the active side. |

> **Navigation**　`?` opens help. `F6` switches language. `F` toggles the board layout. `Esc` backs out of a tool, but **quits on the board**. Use `Fn` with function keys if macOS intercepts them.
