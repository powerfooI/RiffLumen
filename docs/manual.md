# RiffLumen terminal reference

[User guide](guide.md) &emsp; [中文使用指南](guide.zh-CN.md) &emsp; [Quick start](tui.md#quick-start) &emsp; [STRIKE preset](ampero.md#strike-preset) &emsp; [DAW plug-ins](plugins.md)

## Language

The first terminal session and command-line help default to English. Press **F6** on any page, including help, search and save, to switch between English and Simplified Chinese. On the main board you can also click the language button next to RIFFLUMEN. Switching languages keeps your current board, monitoring state and text entries intact. The TUI saves the selection on normal exit.

| Setting | Scope |
| --- | --- |
| `--lang en` or `--lang zh` | Choose the startup language for this run, overriding the environment. |
| `RIFFLUMEN_LANG` | Set to `en` or `zh` in your shell profile to choose a persistent default. |
| No setting | Use the saved TUI language, then English. Command-line help ignores the session file. |

Locale tags such as `en_US.UTF-8` and `zh-CN` work too. An unsupported language on the command line produces an error. Run `rifflumen --lang zh --help` to read the command-line guide in Chinese.

Preset names, model names, filenames, parameter identifiers and shortcuts are shared across languages. Messages from the operating system, audio drivers and decoders may appear in their original language.

## Resuming a session

Quit with **Q** or **Ctrl+C** to save the active board, including pending edits, its save point, device identifiers, channels, MASTER, language, layout, matching preference, favorites and recent presets. RiffLumen replaces `session.json` atomically in the library root. A separate `--home` gives you a separate session. Press **S** to keep a named preset independently of this snapshot.

### Recover after an interruption

Board, save-point, favorite, recent-item and setlist changes schedule a separate `recovery.json` in the library. Writes start after two seconds without edits, or after ten seconds of continued editing. The newest edits may be missing if the application stops before the next write completes. The recovery file contains the active side, not the undo history, audio recordings or the other comparison side.

On the next interactive start press **R** to restore, **D** to discard the copy, or **Q** to leave the copy for later and quit. Restore leaves monitoring stopped and caps a saved positive MASTER at 0 dB unless you explicitly pass `--gain`. A clean quit replaces `session.json` before removing the recovery copy. Named presets remain independent.

If the normal session is damaged or depends on an unavailable asset, you can still restore a valid recovery copy. Automatic saves stay off to preserve both files. Press **S** to save the recovered preset separately.

Only one terminal per library writes automatic session files. If you start with an explicit preset and a pending recovery copy, the preset opens without changing either session file. Start again without a preset to resolve the copy. Use a different `--home` for independent sessions.

Monitoring, recording and backing playback always start stopped. Check the restored level before pressing **Space**. If a device or channel is unavailable, the app uses its usual selection for that endpoint and drops any positive saved master boost. If session loading fails, including when a model is missing, RiffLumen keeps the startup board, drops any positive saved boost and disables autosave for that run to preserve the original file. Restore the missing asset before restarting, or move the unreadable session file aside to start fresh. You can still save individual presets with **S**. A preset or model chosen at the command line overrides the saved board. Use `--gain 0` to start at unity. Exports, imports, plug-ins and offline rendering ignore the session file.

### Input settings shared with the desktop app

The terminal restores input EQ and global locks from the same library. If several presets sound different after a guitar change, check the board status. Press **Ctrl+G** to reset the live EQ and release all locks. This leaves the saved guitar profiles and presets intact. To recall a guitar or edit its saved settings, quit the terminal and open [F4 → Instruments](studio.md#instrument-profiles) in the desktop app.

## Monitoring and routing

Check the selected devices and channels before you start. Use the same audio interface for input and output when possible to avoid drift between independent clocks. RiffLumen captures one instrument channel and processes it in stereo. Selecting a final unpaired output channel downmixes the signal to mono. All other output channels are silent.

| Board key | Action |
| --- | --- |
| Space | Start or stop monitoring. Stopping also finishes recording and closes the files. |
| ↑ ↓ and ← → | Select the input and output devices respectively. Scroll through devices continuously. After about 180 ms RiffLumen switches to the last selection. |
| C and P | Cycle the input channel and output pair respectively. |
| 1 2 3 4 5 | CLEAN, CRUNCH, LEAD, SPACE, STRIKE |
| 6 7 8 9 0 | BASS DI, GLASS, HEAVY, SWELL, DUAL |
| F2–F5 | Recall shared user slots 1–4. |
| F6 | Switch languages. |
| A | Open the comparison page. |
| F7 | Switch the active side. |
| N or F8 | Toggle loudness matching in the monitor. |
| H or F9 | Show the performance page. In Practice, H still taps tempo. |
| Ctrl+Z | Undo the last board change. |
| Ctrl+Y | Redo the last board change. |
| Ctrl+G | Reset live input EQ and release all global locks. |
| Tab and Shift+Tab | Cycle through the four macro controls. |
| [ ] or mouse wheel | Adjust a control. Click its title or press Enter to toggle it. |
| B and E | Toggle global bypass and ambience respectively. |
| + and − | Adjust monitor gain from −60 to +60 dB in 1 dB steps. |
| M | Mute monitoring, including the backing track and click. Recording continues. |
| G | Measure input and chain levels. |
| F | Switch between the full board and compact layout. |
| ? or F1 | Open help. Esc closes help or returns to the board. |
| Q or Ctrl+C | Quit. While editing a name, press Esc first or use Ctrl+C. |

Channel changes crossfade over one audio callback. Switching devices may cause a brief pause while the new device starts. If it fails to open, the previous device stays active. Try a 256-frame buffer if XRUN keeps rising. The standalone application defaults to 48 kHz and 128 frames. It also supports 44.1 and 96 kHz and buffer sizes of 64, 256 and 512 frames. The buffer accounts for only part of the total latency.

## Levels and calibration

MASTER starts at 0 dB on first use. Later sessions restore the last setting. **Turn down your headphones or speakers before enabling monitoring.** To use the previous level, start with `--gain -18`.

Use **+** and **−** to adjust the guitar, backing track and click together. Switching presets preserves MASTER. The center position is 0 dB. The knob turns orange at +20 dB. At +60 dB, the signal amplitude increases 1,000 times before limiting. Raise the level gradually from 0 dB and reduce MASTER if OUT frequently shows CLIP.

The `--gain` option accepts whole numbers from −60 to +60. Offline rendering bypasses the monitor limiter, so check exported peaks before playback.

If only one preset sounds quiet, calibrate that preset individually.

1. Start monitoring, turn off bypass and press **G**. Play at your usual intensity for three seconds.
2. To correct the input level, press **I**. The target peak is −12 dBFS and the maximum boost is 12 dB. If the physical input clips, reduce the interface gain first. Input compensation changes how hard you drive the effects.
3. Press **G** to measure again. Press **G** once more to apply the proposed preset level or **Esc** to cancel. The suggestion targets about −18 dBFS RMS during active playing, leaves 3 dB of sample peak headroom and adds at most 12 dB per pass. Results depend on your instrument and playing style.
4. Press **S** to save. Monitor gain and device selections are independent of the preset. The live bus has a stereo-linked peak limiter at −1 dBFS. OUT shows the level before limiting. Recordings and offline float exports retain the original headroom, so check waveform peaks before playback.

## Comparing two tones

1. Choose a preset and press **A** on the board. The current sound stays in A. B starts as an editable copy and becomes the active side. These are two complete boards, each with its own A, B and POST signal lanes.
2. Use a number key or **L** to load another preset into the active side. Click a card, press **←** or **→** to select a side, or **Tab** to switch. **Esc** leaves the page with the pair available. **F7** switches sides from the board, chain or practice page.
3. To compare the same performance, record with **R**, stop with **R** and press **Y** to reamp. You can also open a dry WAV under **L → TAKES**. Use **O** to loop and **Enter** to play or pause. Switching sides keeps the playback position. A new chain can reset effect tails.
4. Press **N** to match loudness. In a pair the louder side is attenuated toward the quieter one. Outside a pair, signals above −21 LUFS are attenuated toward that reference. Each adjustment is capped at 60 dB of attenuation. A silent or very short reference gives no correction.
5. **C** on the comparison page keeps the active board and drops the alternate. Save any other edits first. The alternate and both undo histories are temporary.

The meter estimates integrated loudness using the same two-second synthetic pluck for both sides. Loading a dry take substitutes up to its first six seconds at the original speed and pitch. Analysis runs in the background and keeps the previous trim until the new result is ready. An estimate can differ from your own playing. Matching changes only the monitored instrument, after the recording tap and before the backing, click, MASTER and limiter. Bypass suspends it. Preset files, calibration, recordings and offline renders keep their original levels.

## Scenes

Press **V** on the board. Each preset can hold three snapshots named Clean, Rhythm and Lead. **D** creates a starting trio only if all slots are empty. Rhythm copies the current settings. Clean reduces input by 9 dB and bypasses drives, delay and reverb. Lead adds 3 dB of input and enables the time effects already in the chain. Check levels before playing. You can store any settings in any of the three slots.

- Choose a slot with the arrows. **W** writes the current settings to it and **Delete** clears it. Click a stored card or use **1–3** on this page to recall it. **F10–F12** also work from the board, chain or practice page. On macOS you may need the Fn key.
- Press **V** or **Esc** to edit the current board. To update a scene, return with **V**, select the destination with the arrows and press **W**. Recalling a scene discards unstored changes to those controls. **Ctrl+Z** undoes a recall, store or clear. Press **S** to save the whole preset.
- Scenes store input trim, output level, parallel blend, effect switches and all parameter values. Routing, files and MIDI assignments are shared. Settings follow moved pedals. A newly inserted pedal keeps its current settings until you store it in that scene. MASTER, mute, bypass and transport remain unchanged.

## Setlist

Press **D** on the board to open the setlist. Press **W** to append the current board, including unsaved settings and all three scenes. Load a different factory sound with **1–9** or **0** and press **W** again. The filled dot marks a match with the playing board. The cursor selects the row to edit.

- **↑ ↓** select a row. **← →** move it. **Delete** removes it. **Enter** or a click recalls it.
- **Page Up** and **Page Down** recall the previous or next entry with wraparound. On this page only, free MIDI CC 93 and 94 perform the same actions on press. Existing mappings take precedence.
- The setlist is saved with the session on normal exit, up to 24 boards or 1 MiB. It references the original NAM and IR files and leaves master volume outside the snapshot. Press **Esc** to return.

## Delay and reverb trails

Press **P** on the Scenes page to toggle trails for the standalone session. Full preset recalls and scene changes that replace active time effects let the outgoing delay and reverb ring for up to eight seconds. The old chain stops receiving your playing over one block. A further recall fades the oldest tail so only one previous rig stays active. Active A/B pairs keep isolated crossfades for comparison. Bypass, mute, MASTER and peak protection still apply to the mix. An overlapping tail is part of the wet recording. The plug-ins and offline renderer keep their original behavior.

## Performance

Press **H** on the board or **F9** to open diagnostics. Dashes indicate unavailable measurements.

- **DSP** shows the last effects block and the maximum since monitoring started. The nominal block budget is the configured frame count divided by sample rate. Queue fill is sampled after a write attempt.
- **Callbacks** measures the active input and output callbacks separately. Input includes DSP, playback, capture, mixing, protection and queue writes. Output includes queue reads and channel mapping. P99 is the nearest-rank 99th percentile over up to 256 recent calls per stream. These are execution times, not CPU percentages or round-trip latency. Hardware callback sizes may differ from the configured DSP block.
- **XRUN** counts queue overflow (a dropped block), output starvation after playback starts and device-reported xruns. The total counts reports, which can share a cause.
- **Levels** shows sample peaks for IN, OUT before protection and POST after the linked limiter, before queueing and channel mapping. Reduction is the largest attenuation since the last meter refresh, including release. **LIMIT** appears when every block reaches at least 1 dB of reduction for half a second. Lower MASTER to restore headroom.

## Editing the signal chain

Press **X** or click **Chain** at the bottom of the board. Press **0** on the board to try the dual-lane DUAL preset. A terminal of at least 100 × 32 is recommended. Smaller windows keep both lanes, POST and all 39 effects in the bank, with compact bars or text for parameters.

A and B receive the same input. Signal flows from left to right and the mix feeds POST. With B empty you hear only A. Adding a first effect to B activates the preset's B mix. Leave A empty to use it as a dry path. Click a lane label on the left to access input gain, preset level and B mix under MASTER. A board can contain up to 32 blocks.

- Drag an effect from the Dynamics, Drive, Amps, Tone, Modulation, Delay or Effects column. Drop on **+** to append to a lane. Drop on the left half of a card to insert before it or the right half to insert after it. Clicking a bank entry inserts it after the selection, or at the start of the current lane if MASTER is selected.
- Drag cards within or between lanes to move them with their parameters, switch states, file references and MIDI bindings. An orange line and a footer message show the destination. Press **Esc** or release outside the lanes to cancel. On long chains, click the side arrows or scroll over a lane to select a block.
- NAM and Cabinet IR open a file browser. Press **Enter** to confirm or **Esc** to cancel. Other effects take effect on drop. Click a card to select it and click again to toggle it. Scroll over a selected parameter to adjust it.
- Click **S** at the top right to save. An asterisk marks unsaved changes. Mouse editing requires a terminal that forwards press, drag and release events. The keyboard controls below work even if the terminal intercepts the mouse.

| Key | Action |
| --- | --- |
| V | Cycle through A, B and POST, selecting MASTER in each lane. |
| Shift+V | Move the selected block to the end of the next lane. POST wraps to A. |
| ↑ ↓ | Select blocks and MASTER in signal order. |
| A | Choose from the full list and insert after the current block. You can stack multiple NAM or IR blocks. |
| D or Delete | Remove the selected block from the working copy. |
| Comma and period | Move the block one position earlier or later. |
| Enter | Toggle the selected block. With the mouse, click once to select and again to toggle. |
| Tab and Shift+Tab | Cycle through all parameters. Wide layouts display up to three knobs per page. Click the numbered block heading to change pages. |
| ← → or [ ] | Adjust a parameter. Hold Shift for larger steps. On wide screens you can also scroll over the knob. |
| I | Replace Brit 2204 or NAM with a NAM model, or V30 4x12 or Cabinet IR with an IR. Replacing a file with one of the same type keeps MIDI bindings. Other selections open the model library for the current lane. |
| Z, Shift+Z and U | Learn a parameter CC, learn a switch CC or clear the selected block's bindings. |

Classic Amp and British 800 include cabinet filtering. Brit 2204 models the head separately and pairs with V30 4x12 or Cabinet IR. NAM and the built-in amps average the left and right inputs before processing and send the result to both channels. Place chorus, pan, delay and other stereo effects after the amp to preserve stereo width. Pitch Shift covers ±24 semitones. Mix in the dry signal for fixed-interval harmony. Doubler delays the right channel slightly.

On the board, DRIVE controls the first amp or gain block found in A, POST, then B. TONE controls the first Tilt or Green Drive Tone control. The ambience macro looks for echo, delay or reverb in POST first. Adjusting a macro after removing its target adds a basic replacement block.

For [STRIKE](ampero.md#strike-preset), DRIVE adjusts Brit 2204 Gain and TONE adjusts Green Drive Tone. AMBI links Dual Delay and Concert. Press **E** to toggle both or **X** to edit them independently.

## Parallel routing

Load **6** (BASS DI) and press **W** from the board. Press **→** to share the first compressor. Move down to Crossover and press **→** for 800 Hz. The compressor now processes both paths before the split. The EQ receives the lows and the drive and amp receive the highs. The right pane shows the resulting order on wider terminals.

Choose a row with **↑ ↓**, **Tab** or a click. Adjust with **← →** or **[ ]**, use **{ }** for larger steps, **Delete** for the default and **S** to save. **Ctrl+Z** undoes an edit.

- **Shared A slots** counts pedals from the start of A. Removing a pedal or moving it to another path reduces the shared count if it exceeds the new length of A. Reordering within A keeps the split in place. An empty B bypasses routing. Press **X** to add a B pedal.
- Full range duplicates the signal. The crossover spans 40–12,000 Hz. Its complementary bands sum to the input with neutral processing and a 50/50 mix. Moving the mix to an extreme can boost one band by up to 6 dB.
- Each return has trim from −24 to +12 dB, stereo balance, an alignment delay of 0–2048 samples and polarity inversion. The linear blend feeds POST. Scenes can change the blend. The split and return settings are shared across scenes.

## NAM and cabinet processing

Press **X**, select a block with **↑ ↓**, choose a parameter with **Tab** and change it with **← →** or the mouse wheel. Press **S** to save your choices. Replacing a file with one of the same type preserves these settings. Older presets default to `Auto`, `Full` and `Dedup Off`.

| Block | Parameter | Options |
| --- | --- | --- |
| NAM | Engine | `Auto` preserves the model's activation functions. It uses fused computation for compatible mono WaveNets on ARM64 with NEON and falls back to nam-rs for other models and platforms. |
| NAM | Engine | `Fast` replaces WaveNet Tanh with Fasttanh at load time. This may change the sound slightly. Models using only LeakyReLU are unchanged. |
| NAM | Engine | `Reference` forces the original nam-rs inference path for comparison with Auto. This affects NAM only. |
| Cabinet IR | Length | `Full` keeps the entire response. Limits of `8192`, `2048` and `512` samples at the engine rate correspond to about 171, 43 and 11 ms at 48 kHz. Truncated responses fade out linearly over the last millisecond or so. |
| Cabinet IR | Dedup | `On` keeps only the first complete period shared by all channels when the whole file consists of exact repetitions. The default is `Off`. |

The cabinet processor deduplicates, resamples and then applies the length limit. For a 48 kHz file containing two identical 24,000-sample sections, deduplication removes the copy that arrives 500 ms later. Deduplication and truncation can both change tone and loudness. RiffLumen leaves the source file and gain unchanged. Use the defaults for acceleration that preserves the original tone.

Changing these settings rebuilds the chain on the control thread. During monitoring, the new chain crossfades in at the next available block. Delay and reverb history reset. Plug-ins read saved settings on activation.

```sh
rifflumen --inspect-ir cab.wav
rifflumen --nam amp.nam --ir cab.wav --nam-engine fast --ir-length 8192 --ir-dedup
rifflumen --preset board.json --nam-engine reference --export-preset reference.json
```

Command-line overrides apply to every block of the matching type for that run. Edit blocks individually on the chain page.

## Local library

An explicit `--home DIR` takes priority over `RIFFLUMEN_HOME`, then `$XDG_DATA_HOME/rifflumen`. Without an override, Windows uses `%LOCALAPPDATA%\rifflumen` and other platforms use `~/.local/share/rifflumen`. Windows keeps using the older home directory library if it exists and the new library does not. The terminal creates these directories on first use.

| Directory | Contents |
| --- | --- |
| `presets` | Versioned user presets in JSON. The library also lists the ten built-in presets. |
| `models` | Local .nam files, including the full-size model from an A2 container. |
| `cabs` | Mono or stereo WAV cabinet IRs, 32–192 kHz, up to two seconds long. |
| `tracks` | Mono or stereo WAV, MP3, FLAC, Ogg Vorbis, AAC or AAC in M4A. |
| `takes` | Paired dry and wet WAVs from recording, plus exported loops. |
| `plugin` | Shared DAW slots `1.json` through `4.json`. |

Press **L**, change categories with **← →**, select a file with **↑ ↓**, load it with **Enter** and refresh with **U**. Press **/** to search filenames, relative paths and factory preset names in the current category. Separate terms with spaces. Press **Esc** to clear the search. You can organize models and cabinets in subdirectories.

In the preset, NAM and cabinet tabs, click the star beside an item or press `*` to add or remove a favorite, including while searching. Click the collection tabs or press **F** outside the search field to cycle All, Favorites and Recent. Recent keeps the 20 latest distinct entries across these tabs, newest first. Each tab shows only entries in the current index. Entries use file paths or factory indices so duplicate names stay distinct. Missing files disappear when you refresh. Collection order leaves MIDI program numbers unchanged.

Press **V** to change the target lane. Loading a NAM from the library replaces the first amp in that lane and keeps the existing cabinet. Full-rig models usually include a cabinet, so bypass any redundant IR. A failed load leaves the current board intact. Models must match the engine sample rate.

Cabinet IRs are resampled automatically. When you load a new IR from the library or replace the cabinet with `--strike --ir`, RiffLumen estimates an initial attenuation between −48 and 0 dB from the strongest frequency response across both channels. Edit and save the level on the chain page. Saved presets retain their stored levels. Specifying an IR on its own with `--ir` for offline rendering preserves the original level.

Press **S** and enter a preset name. **Delete** clears it. Press **Enter** to save and press it again to confirm an overwrite. **Tab** switches to plug-in slots. Use **Ctrl+Z** and **Ctrl+Y** to undo and redo up to 64 board changes per side, including preset loads, macro and chain edits, calibration and MIDI edits. A new edit clears redo. Monitor gain, device routing, transport and file writes stay outside this history. Presets store block order, switch states, parameters, file references, level compensation and MIDI bindings. When moving the library, take the models and IRs with it. JSON files contain references to these assets.

## Moving and sharing presets

```sh
cargo run --release -- --preset my-rig.json --pack MyRig
cargo run --release -- --preset MyRig/preset.json
cargo run --release -- --import MyRig
```

The first command creates a new folder. Copy the entire folder to another computer, then use the second command to audition the preset directly or the third to import it into the local library.

Each package contains `preset.json` and the referenced NAM models and cabinet IRs. Each asset can be up to 64 MiB. Import verifies SHA-256 checksums and deduplicates by content. Repeated imports reuse existing files. A name collision with different content produces an error. Checksums help detect corruption. Use trusted sources and check redistribution rights for models and IRs before sharing.

## Phrase looper and drums

Press **U** from the board or Practice. Use **Space** to start monitoring. Keep the monitor running until you export the loop. Closing or replacing the audio stream discards the in-memory phrase.

1. Before recording, **F** selects dry or wet. Dry playback passes through the current board. Wet playback keeps the original processing. **I** toggles bar sync for the first take.
2. **← →** set tempo. **K** toggles the click. **D** cycles Off, Rock, Dance and Funk. The drums follow the practice transport. Backing audio, click and drums stay outside the recorded loop.
3. Press **Enter** to record and again to close the phrase and play. With bar sync, each boundary waits for a downbeat. Recording ends automatically at 30 seconds. Tempo changes do not stretch an existing phrase.
4. **Enter** during normal playback overdubs one complete lap. **Y** cancels an unfinished pass or toggles the most recently completed pass. **Z** reverses playback. **O** toggles half speed. Return to forward 1× playback before overdubbing.
5. **P** stops the loop and **Enter** restarts it. **W** while stopped writes a stereo float WAV to the takes directory at original speed and direction. **Delete** clears the loop.

On this page, free MIDI CC 90, 91 and 92 correspond to **Enter**, **P** and **Y**. The first recording allocates two stereo buffers on the control thread, about 22 MiB at 48 kHz.

## Practice and recording

Start monitoring with **Space**, then press **J**. Playback, recording, the metronome and the tuner all use the monitor clock. Select a backing track under **L → TRACKS** or launch with `--track song.mp3`. Tracks decode in the background. Each file is limited to 57.6 million frames, about 20 minutes at 48 kHz.

Short tracks stay in memory. Tracks longer than 262,144 frames use a temporary file for decoded stereo audio, about 22 MiB of disk space per minute at 48 kHz. RiffLumen reads ahead during playback. A jump outside the buffered audio may briefly pause the track while the new position loads. Stopping monitoring keeps the track available. The temporary file is released when the last reader closes, usually after replacing the track or quitting.

- **T** toggles the monophonic tuner. It reads the raw instrument input and defaults to A4 = 440 Hz. Mute the other strings while tuning.
- **K** toggles the metronome. Practice and Looper share the last nonzero click volume for the session. The first toggle starts at 25%. Tap **H** to set the tempo. Use **↑ ↓** to select tempo, beats per bar, click volume, backing volume, playback speed or transposition. Use **← →** to adjust. Speed ranges from 25% to 200% and pitch from −12 to +12 semitones. Large speed changes may sound grainy.
- **Enter** plays or pauses. **[ ]** seeks in five-second steps. Larger terminals show the beat, waveform and playhead. Click the waveform to seek. During playback, press **A** to mark the loop start and **B** to set the end and start looping. **O** toggles looping and **C** clears the region. Loop controls take priority over other uses of **B** and **C** on this page.
- **R** starts or stops recording. RiffLumen writes mono dry and stereo wet 32-bit float WAVs. The recording tap precedes monitor mute, monitor gain, backing track, click and bus limiter. The writer drains its queue before closing and reports frames dropped if the disk falls behind.
- Press **Y** after recording to reamp the latest dry take. You can also select a file ending in `-dry.wav` under **L → TAKES**. Playback replaces the live guitar input, so you can compare presets on the same performance. Wet recordings play as ordinary backing tracks.

## MIDI

```sh
cargo run --release -- --midi-list
cargo run --release -- --midi 0
```

MIDI starts disconnected. After you select an input port, RiffLumen accepts Program Change and CC 0–119 on all channels. Using the raw MIDI numbers, PC 0–9 recall factory presets and 10–13 recall shared user slots. From 14 onward, program numbers select files in `presets` sorted by path. Fixed slots work best for live use. Switches turn off at values 0–63 and on at 64–127. Press **S** to save bindings.

### Scene footswitches

On the **V** page select a stored scene with the arrows. Press **Z** and step on a momentary footswitch. To set the number without a connected pedal, press **[** or **]**. The first assignment starts at CC 80, 81 or 82 for the corresponding scene and skips occupied numbers. **U** removes the assignment. A press triggers once at 64 or above. Send a value below 64 to rearm it. A scene CC is reserved for that slot. Rewriting the slot retains the binding and clearing the scene removes it.

### Expression and grouped controls

In **X**, select a pedal and parameter. Press **Z** and move the expression pedal. By default CC 0–127 spans the full parameter range. Adjust the knob to the desired heel value and press **Y**. Adjust it to the toe value and press **Shift+Y**. The endpoints can appear in either order. Use **U** to clear all bindings and ranges on the selected pedal.

Repeat the learn step on more parameters or use **Shift+Z** for an effect switch, moving the same physical controller each time. For example, let CC 11 increase a drive setting while reducing output level and enabling a delay in the upper half of the sweep. Scene recalls restore stored knob values. Later CC events take control again. Save the preset with **S**. Presets containing scenes or expression ranges require a reader that supports those optional fields.

## Offline rendering

```sh
cargo run --release -- --render dry.wav output.wav --crunch --echo
cargo run --release -- --render dry.wav wide.wav --factory 10 --stereo --gain -12
cargo run --release -- --render dry.wav wet.wav --nam amp.nam --ir cab.wav --stereo
```

The input WAV can have one or two channels and must match the engine sample rate. With no preset or effects selected, the output is dry. The renderer defaults to mono and 0 dB gain. Add `--stereo` to keep both channels. After processing the input in blocks, it renders up to 60 seconds of effect tails. Rendering leaves the audio interface closed and refuses to overwrite an existing file.
