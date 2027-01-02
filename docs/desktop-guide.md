<img src="screenshots/rifflumen.png" width="80" height="80" alt="">

# RiffLumen Desktop User Guide

**English** &emsp; [简体中文](desktop-guide.zh-CN.md) &emsp; macOS &emsp; GPUI &emsp; 0.4.0

Start with chapters 01–08 to connect, tune and save your first sound. For a second guitar, see chapters 09–10. For missing sound, go to chapter 22.

_Captured in the macOS desktop app. Instrument profiles are shown offline. Other examples use a test signal. Device names, guitar names and meter readings are illustrative._

## Contents

### Start playing

- [01 Connect your instrument](#01-connect-your-instrument)
- [02 Find your way around](#02-find-your-way-around)
- [03 Select an input and an output](#03-select-an-input-and-an-output)
- [04 Hear your first note](#04-hear-your-first-note)
- [05 Tune one string at a time](#05-tune-one-string-at-a-time)
- [06 Set the listening and preset levels](#06-set-the-listening-and-preset-levels)
- [07 Give a clean sound some echo](#07-give-a-clean-sound-some-echo)
- [08 Save and recall your sound](#08-save-and-recall-your-sound)
- [09 Save input and EQ for each guitar](#09-save-input-and-eq-for-each-guitar)
- [10 Choose a sound when switching guitars](#10-choose-a-sound-when-switching-guitars)

### Edit and practice

- [11 Add, move and replace effects](#11-add-move-and-replace-effects)
- [12 Slow down a difficult passage](#12-slow-down-a-difficult-passage)
- [13 Record once and try other sounds](#13-record-once-and-try-other-sounds)
- [14 Loop a phrase with drums](#14-loop-a-phrase-with-drums)

### Sound and stage

- [15 Compare two sounds at equal level](#15-compare-two-sounds-at-equal-level)
- [16 Split a bass sound across two paths](#16-split-a-bass-sound-across-two-paths)
- [17 Try a NAM model or cabinet IR](#17-try-a-nam-model-or-cabinet-ir)
- [18 Switch scenes within a song](#18-switch-scenes-within-a-song)
- [19 Build a setlist for a performance](#19-build-a-setlist-for-a-performance)
- [20 Find files and share a sound with a plug-in](#20-find-files-and-share-a-sound-with-a-plug-in)
- [21 Control an effect with a MIDI pedal](#21-control-an-effect-with-a-midi-pedal)

### Help and reference

- [22 Trace a missing or unexpected sound](#22-trace-a-missing-or-unexpected-sound)
- [23 Shortcut reference and first practice session](#23-shortcut-reference-and-first-practice-session)

## 01 Connect your instrument

**Turn down the headphones or speakers first.** You need an electric guitar or bass, an instrument cable, an audio interface and wired headphones. The factory presets include everything for the first lesson.

### Connect the hardware

1. Connect the interface to your Mac. Plug the instrument into its instrument input and note the socket number. Choose **INST** or **Hi-Z** if available. Turn up the volume on the instrument.
2. Plug headphones into the interface. For powered monitors, connect the left and right main outputs. Start with one listening setup so you can trace the signal.
3. Turn **Direct Monitor** off on the interface. If it has an input and playback blend, turn it toward **Playback** or **USB**. This lets you hear the sound coming back from the Mac.
4. Open **RiffLumen.app** in Finder. Allow microphone access when macOS asks. Audio interfaces use this permission too.

### If you have the source code

Skip this section if you have the app. Install Rust, Python 3 and Xcode Command Line Tools. Open Terminal, type `cd` followed by a space, drag the extracted project folder into the window and press Return. Run these commands one at a time.

```sh
python3 desktop/bundle.py
open desktop/target/bundles/RiffLumen.app
```

The first command builds and locally signs the app. The first build downloads dependencies. To open it later, double-click the app in `desktop/target/bundles`. The desktop and terminal apps share a library. Quit one before opening the other.

> **Ready to continue**　Look for Monitor at the top right and STOPPED at the bottom left. You will hear the processed instrument once you select the channels and start monitoring.

**First launch**　A new library opens **Sound check** on CLEAN. Skip with **Pedalboard** and return with F4 → Sound check. Choose both devices and check the suggested format. Lower the volume and click **Test output** to hear left then right, or a single tone for a mono channel. Start monitoring and play during **Measure 3 s**. If your channel is quiet, click **Use CH** to try the detected channel and measure again. Reduce the interface gain if the input is near clipping.

[Back to contents](#contents)

## 02 Find your way around

![The pedalboard with STRIKE loaded. Start monitoring at the top right and adjust listening volume at the bottom right.](screenshots/desktop/en-home.webp)

_The pedalboard with STRIKE loaded. Start monitoring at the top right and adjust listening volume at the bottom right._

**Learn four areas first.** Choose **••• → English** at the bottom of the sidebar if the interface is in Chinese, or press `F6`. Your Mac may require the `fn` key with the function keys.

| Area | What to use it for |
| --- | --- |
| Top bar | **IN** selects the instrument input. **OUT** selects where to listen. Choose **Tools → Practice** beside Tuner and Monitor. |
| Library on the left | Choose **Presets → Factory** for complete sounds. **Local** holds your own. A star only changes favorite status. |
| Signal chain | Each card is an effect. Select the card to see its controls below. Click the small light at the top right of the card to switch it on or off. |
| Footer | Check LIVE at the left, meters in the middle and Master at the right. Press **F4** for studio settings and instrument profiles. |

The preset name, Undo and Save appear above the signal chain while you edit a sound. Tuner, Studio and Practice hide that bar. To check your recording tone, start monitoring and look above the Record button in Practice. During blind listening, the library also hides the selection highlight.

> **Back to the board**　Press Esc to close menus and panels one at a time. From **Audio format**, press Esc once to return to **Studio settings** and again to return to the pedalboard. Press F4 or click **×** to close settings in one step. The app can restore your previous sound. Monitoring always starts off.

[Back to contents](#contents)

## 03 Select an input and an output

![The checkmark shows the selected device. The green button shows its input channel.](screenshots/desktop/en-io.webp)

_The checkmark shows the selected device. The green button shows its input channel._

**Choose a channel.** Click to switch, or use ↑ ↓ for devices and ← → for channels. Press Return to confirm or Esc to cancel.

1. Click **IN**. Find your interface and choose the input carrying the guitar. For socket 1, try **CH 01**. Check the USB routing if the numbers differ.
2. Click **OUT**. Choose the pair feeding your headphones or speakers. The selected pair turns blue. Main outputs often use **CH 01–02**.
3. Click **Monitor** at the upper right or press Space. Allow audio input if prompted. Look for **LIVE** at the bottom left and **Stop** at the upper right.
4. Pluck one string. The green **IN** meter should move with each note. If it stays still, check the channel, instrument volume and interface input gain.

> **Missing interface**　Check that the Mac sees the device, reconnect it and click Rescan. The default is 48 kHz and 128 frames. Check **F4 → Audio format** and input permissions if monitoring fails.

**Before upgrading**　[Back up and restore the library](releases/0.4.0.md#back-up-and-restore). For an audio change, open **F4 → Audio format** and choose **Stop & apply**. Check the interface before restarting monitoring. Finish recordings and export any loop first.

[Back to contents](#contents)

## 04 Hear your first note

![With CLEAN selected, the IN, OUT and POST meters follow your playing. The gray Twin Echo is off.](screenshots/desktop/en-clean.webp)

_With CLEAN selected, the IN, OUT and POST meters follow your playing. The gray Twin Echo is off._

**Monitoring** lets you hear the signal coming back from the computer as you play. Check for LIVE. Start with Mute and Bypass off.

1. Click **Presets → Factory → CLEAN** in the Library. Pluck a single string repeatedly and raise the interface headphone level slowly until comfortable.
2. Keep the volume low. Try **CRUNCH** and **STRIKE**. Play the same short chord with the same attack. Listen for grit and the way the sound fades. Bass players can start with **BASS DI**.
3. On the pedalboard press **B** to bypass the whole chain and hear the dry instrument. Press it again to restore the effects. The two levels may differ.
4. Press **M** to mute the app. Pluck again. The amplified sound should disappear. Press **M** again to unmute, then return to **CLEAN**.

> **Still hearing amplified notes**　Check direct monitoring on the interface and input monitoring in other music apps. You will still hear the physical strings. For silence or unexpected levels, see chapter 22.

[Back to contents](#contents)

## 05 Tune one string at a time

![A2 is the open fifth string on a guitar in standard tuning. At about 110 Hz the indicator sits inside the green zone.](screenshots/desktop/en-tuner.webp)

_A2 is the open fifth string on a guitar in standard tuning. At about 110 Hz the indicator sits inside the green zone._

1. Keep **LIVE** on. Click **Tuner** or press **T**. The tuner measures the dry input and mutes the app output. Press **M** to toggle mute. Use the buttons beside A4 to adjust the reference from 430 to 450 Hz. Click the value to reset to 440 Hz.
2. Start with the thickest string. Dampen the others, leave this one open and pluck once. Let the reading settle. Check the note and octave before looking at cents.

| Standard tuning | Thickest to thinnest |
| --- | --- |
| Six-string guitar | 6 E2&emsp;5 A2&emsp;4 D3&emsp;3 G3&emsp;2 B3&emsp;1 E4 |
| Four-string bass | 4 E1&emsp;3 A1&emsp;2 D2&emsp;1 G2 |

3. **Auto** follows the nearest chromatic note. To lock a target, choose Standard, Drop D, DADGAD or Bass and click a string or press its number. For example, choose Drop D and press **6** to lock onto D2. Press **0** to return to Auto.
4. **Negative, left** means flat. Tighten slightly. **Positive, right** means sharp. Loosen slightly. Pluck again after each small change. The center turns green within ±3 cents.
5. Check all strings a second time. Press **T** to return to the effects and restore the previous mute setting.

> **Right letter, wrong number**　Check the octave. If the target is A2 and the tuner reads A3, check for a harmonic or another ringing string before tightening any further.

[Back to contents](#contents)

## 06 Set the listening and preset levels

![Click the meters or press F9. Gain controls sit on the left and performance on the right. The readings are examples.](screenshots/desktop/en-levels.webp)

_Click the meters or press F9. Gain controls sit on the left and performance on the right. The readings are examples._

**For more headphone volume**, use the interface headphone knob or the footer **Master** buttons in 1 dB steps. The footer control leaves recordings unchanged. An amp model’s **Master** is part of its sound.

| What you hear | What to change |
| --- | --- |
| Weak input or interface clipping | Watch **IN**. Play your loudest notes and adjust the hardware input gain to avoid clipping. |
| Too little or too much drive | **Input trim** sets the level entering the pedals and can change the tone. |
| One preset is much louder | Adjust **Preset output** and save. OUT is before the limiter, POST is after it and GR shows how much it turned down. |

### Run a three-second check

With LIVE on and bypass off, press **G**. Play continuously at your usual strength for three seconds. Review the results, apply one suggestion and measure again. Use `⌘Z` for preset edits. For a locked input, see chapter 09.

> **Sustained gain reduction**　If you boosted the master, bring it back toward 0 dB first. Lower the preset output if only one preset triggers limiting. Under sustained overload the monitor recovers more slowly to keep echoes from swelling between notes.

[Back to contents](#contents)

## 07 Give a clean sound some echo

![Select Twin Echo on the POST row. The green light and Enabled label confirm it is on. Mix appears below.](screenshots/desktop/en-echo.webp)

_Select Twin Echo on the POST row. The green light and Enabled label confirm it is on. Mix appears below._

A **preset** holds a chain of effects and their settings. Start with factory CLEAN and change one pedal. Save a copy first if you want to keep earlier edits.

1. Press Esc to return to the board. Choose **Factory → CLEAN**. Play a short note, then damp the strings with your hand. Remember how quickly it stops.
2. Click the center of **Twin Echo** in the **POST** row. Click its gray light or press Return once to turn it on. Look for **Enabled**. Play that short note again and listen for repeats after you stop the string.
3. **Mix** sets how much echo you hear. Listen at the preset’s 32%, click the number below the knob, type `20` and press Return. Play a short phrase and notice whether the repeats obscure the next note.
4. Drag up for more or down for less. Scroll for a small adjustment. Double-click to restore the parameter default. Use `⌘Z` to undo your last change.

> **Check your work**　Look for Edited beside the title. Switch the light off and on to hear the difference. If nothing changes, check Bypass. Keep this sound selected for the next chapter.

[Back to contents](#contents)

## 08 Save and recall your sound

![The arrow beside Save copy opens more options. Rename and Overwrite are dimmed for factory sounds.](screenshots/desktop/en-save.webp)

_The arrow beside Save copy opens more options. Rename and Overwrite are dimmed for factory sounds._

1. **First save**　Click **Save copy** or press `⌘S`. If the number is free, CLEAN becomes **CLEAN 01**. The Library switches to Local.
2. **Choose a name**　Open the arrow menu and select **Save as…**, or press `⇧⌘S`. Enter an unused name such as `Clean Echo`. Press Return to confirm or Esc to cancel.
3. **Check the result**　Remember the new name. Choose Factory → CRUNCH, then **Presets → Local** and click the saved name. Select Twin Echo. Its switch and Mix value should match your edits.
4. **Update a local file**　Choose **Overwrite…** and confirm. Rename only changes the name. For two different versions, use Save copy again.

> **After an interruption**　If a recovery prompt appears, choose Restore and save a new copy. Use `⌘W` to decide later. Discard copy gives up the recovery version.

[Back to contents](#contents)

## 09 Save input and EQ for each guitar

![The live 400 Hz slider reads −2 dB. The saved profile below still shows 0 dB. Edited marks the difference.](screenshots/desktop/en-profile09.webp)

_The live 400 Hz slider reads −2 dB. The saved profile below still shows 0 dB. Edited marks the difference._

**Save up to 32 guitars or basses per library.** Try CLEAN on both guitars to hear how their pickups differ. The screenshot is offline. To listen, turn monitoring on and bypass off.

1. **Set the input.** Press **F4 → Global locks** and enable **Input trim**. Press **F9**, then **G**. Play for three seconds. Choose **Set input** if needed. You can also lock Noise gate, Transpose or Doubler.
2. **Name the guitar.** Press **F4** and choose **Instruments → Save new**. Enter a unique name and confirm. The profile stores trim, EQ and active locks. It starts in **Keep tone** mode.
3. **Listen as you adjust.** Input EQ comes before the pedals. Try 120 Hz for bass, 400 Hz for body, 1.6 kHz for pick attack and 5 kHz for brightness. Each band allows ±12 dB. For a muddy sound try −2 dB at 400 Hz. Double-click one slider to reset it or click **Flat** for all four.
4. **Keep the change.** Check the name on the right. Click **Update input & EQ** and confirm to save trim, EQ and locks. Your preset link and private chain stay intact. To discard the adjustment, click **Load** beside the guitar.

> **Second guitar**　Lower the listening volume. To start fresh, choose **Global locks → Release all**, then **Instruments → Flat**. Calibrate again and choose **Save new** to keep both profiles.

[Back to contents](#contents)

## 10 Choose a sound when switching guitars

![This guitar has a link to STRIKE and a private copy of CRUNCH. Preset is selected, so Load recalls STRIKE.](screenshots/desktop/en-profile10.webp)

_This guitar has a link to STRIKE and a private copy of CRUNCH. Preset is selected, so Load recalls STRIKE._

**Click a name to inspect it. Click Load to switch.** All three modes apply that guitar’s trim, EQ and locks. Master, audio devices and sample rate stay unchanged.

| On recall | How to set it up |
| --- | --- |
| Keep tone | Keep the board to compare guitars through the same pedals. |
| Preset | Choose a factory or local preset, then **Link current**. Load follows the latest saved version. Save edits first. |
| My chain | In **F4 → Instruments**, select the guitar. **Save chain** copies A, B, POST, routing and unsaved edits. The copy stays independent. |

**Try both.** Link STRIKE. Open CRUNCH and save the chain. Each action selects its mode. Choose **Preset → Load** and check the title for STRIKE. Choose **My chain → Load** to return to CRUNCH.

> **Link current dimmed?**　Select a saved preset first. If a NAM or IR file is missing, the previous sound stays in place. Use **Keep tone** until you restore the file.

[Back to contents](#contents)

## 11 Add, move and replace effects

![The plus button opens the effect bank for that row. Here it is ready to add an effect to POST.](screenshots/desktop/en-bank.webp)

_The plus button opens the effect bank for that row. Here it is ready to add an effect to POST._

**Read left to right.** With B empty, sound travels through A and then POST. With effects on B, the two paths run in parallel and merge before POST.

1. Load your saved clean sound and click **+** at the end of **POST**. Click **Room** in the bank to append it after Twin Echo. Play short notes and listen to the space around the repeats.
2. Drag the card between two effects and release over the highlighted gap. To move it to another row, drop it on that row’s **+**. Scroll sideways to see the rest of a long chain.
3. Right-click a card or click **…** below it. **Replace** keeps the position and bypass state but starts the new pedal at its defaults. **Duplicate** adds a copy immediately after it with no MIDI assignments.
4. With a pedal selected, Return toggles it and Delete removes it. **••• → Reset** restores its parameters. Use `⌘Z` to undo and `⇧⌘Z` to redo.

> **Listen to the order**　Move Room before Twin Echo and play the same short notes again. Undo the move or save another version to compare later.

**Revert one pedal**　A gold bar marks an edited pedal. A dot marks each changed parameter. Choose **Revert** or the curved arrow to restore the saved settings and bypass state for this slot. Other pedals stay unchanged. Press ⌘Z to undo. **Reset** in the menu restores the pedal defaults.

[Back to contents](#contents)

## 12 Slow down a difficult passage

![The blue and purple markers enclose the passage. Speed is 60% and Pitch stays at zero. Press Play to resume.](screenshots/desktop/en-region.webp)

_The blue and purple markers enclose the passage. Speed is 60% and Pitch stays at zero. Press Play to resume._

1. Choose **Tools → Practice** or press **J**. Click **Open audio** or press **L** to choose a WAV, MP3, FLAC, Ogg, M4A or AAC file. Lower the volume first. With LIVE on, playback starts after loading.
2. Press Return to pause. Click the waveform just before the phrase and press **A**. Click a later point and press **B**. When Loop lights up, press Return. Use `[` and `]` to jump five seconds.
3. Drag **Speed** to 60%. Leave **Pitch** at zero. After three clean passes, increase the speed. The range is 25–200% and pitch goes up or down 12 semitones. Lower **Backing** if the track covers your instrument.
4. **O** toggles repeat and **C** clears the region. Press **J** to edit your sound during playback. Return pauses the track in Practice. Space stops monitoring altogether.

> **No backing track**　Press K in Practice to turn on the metronome. Click the BPM value, enter 80 and set four beats per bar. Play one note per beat. Tap H to set the tempo by ear. The click has its own tempo, so switch it off or line it up manually for a track.

**Backing library**　Drop audio into Practice to save a copy. The list shows duration on the right and format, sample rate and channels below each title. Hover for the full filename, file size and bit depth when available. Some compressed files report an estimated length. The selected track shows its decoded length. A dash means the duration is unknown.

**Remember a passage**　Set A and B and click **＋ 1** to save the loop, speed and pitch. Each backing file path has three slots. Click the number to cue the passage or × to remove the bookmark.

**Build speed**　Loop at least half a second below 100% speed. Click **＋5% every 3 loops** to cue A. Every three passes adds five percentage points until you reach 100%. Seeking, changing speed or loop points, recording or leaving Practice ends automatic acceleration.

**Continue practice**　Choose **Practice → Projects** or use the card on the next launch. The backing, playhead, loop, tempo, speed, pitch and board come back paused. **Latest take** opens the mixer. **Relink** locates a moved backing. **Dismiss** removes the card and keeps your named project.

[Back to contents](#contents)

## 13 Record once and try other sounds

![Takes lists the dry and wet versions of one performance. Playing a dry file changes the top control to Reamp.](screenshots/desktop/en-takes.webp)

_Takes lists the dry and wet versions of one performance. Playing a dry file changes the top control to Reamp._

1. Stay LIVE and pause any playback. Press **R** or click **Record** at the lower right in Practice. When the red REC appears, play four bars. Press **R** again to finish. Stopping monitoring also ends recording.
2. Open **Recordings** (**Takes** in narrow windows). Each row shows the linked backing track, local date and time, and duration. Hover for full names and seconds. **File** marks a modification time when the recording time is unknown. Click the play icon to hear the recorded tone, or the dry input if that’s the only file.
3. Click a take name or arrow to reveal **Dry**, **Wet**, **Reamp** and **Mix**. Choose **Reamp** or press **Y** to play the last dry take recorded this session through the current rig. Press Return if paused. Switch between CLEAN and STRIKE while listening to the same performance through each chain.
4. Dry playback replaces the live instrument. To play again, pause with Return in Practice and pluck a string. Use **Refresh** if the file list is out of date.

> **Where is the backing track?**　**Guitar only** remembers the backing name and saves the dry input and processed guitar as two separate files. Share `-wet.wav` from `takes` for the processed performance. Before recording, click the mode beside **Record** and choose **4 tracks** to include separate backing and rhythm tracks in the mixer.

**Reamp offline**　Choose your new tone, open **Practice → Recordings → Mix** and click **Render new take**. Monitoring can stay off. Rendering uses the recording’s sample rate, global locks and instrument EQ. Master, bypass and A/B compensation are excluded. Press Esc during rendering to cancel.

The original stays intact. Allow space for another complete take. The new wet track includes effect tails, with matching silence added to the dry and guide tracks. Use **Play A** for the original and **Play B** for the new version. Check Wet, then export **Mix** or **Stems**. Stems use pre-fader levels.

**Command-line export**　Float WAVs can exceed full scale on hot inputs. Try `--gain -6` and check the peak before conversion.

**Versions**　Open **Mix → Versions** to see reamps of this take. Select two in sequence, then choose **Mix & compare**. Add a note or a star. **Restore rig** loads the board and global locks from recording start. Keep external NAM and IR files available. Older takes may only have audio.

[Back to contents](#contents)

## 14 Loop a phrase with drums

![A phrase is playing with the Rock pattern. Press P to stop the phrase before exporting. Keep LIVE on.](screenshots/desktop/en-looper.webp)

_A phrase is playing with the Rock pattern. Press P to stop the phrase before exporting. Keep LIVE on._

**Pause Practice playback first.** Click **Looper** or press **U**. Keep monitoring on until export. Pressing Space to stop monitoring or changing audio streams clears the phrase.

1. Press **F** before recording. **Dry** follows later changes to the effects. **Wet** keeps the original sound, useful for chords under a solo. **D** cycles through Off, Rock, Dance and Funk.
2. Set four beats per bar and press **K** for a click. Press Return on beat one, play two bars, then press Return again to close the phrase and play it. **I** enables bar sync so both actions wait for the downbeat. The limit is 30 seconds.
3. During normal forward playback, press Return to overdub one lap. **Y** cancels an unfinished overdub or toggles the last layer. **Z** reverses playback and **O** switches to half speed.
4. Press **P** to stop the phrase, then **W** to export to `takes`. Return resumes playback. Delete asks before clearing. The stereo WAV plays forward at original speed and excludes drums, click and backing.

> **Two ways to record**　Use R to capture a performance. Use U to open the looper when you want a short part repeating while you play over it.

[Back to contents](#contents)

## 15 Compare two sounds at equal level

![A holds CLEAN. The blue outline shows that B is selected and now contains CRUNCH.](screenshots/desktop/en-ab.webp)

_A holds CLEAN. The blue outline shows that B is selected and now contains CRUNCH._

**Play the same part.** Save any work you need, choose CLEAN, then choose **••• → Compare A/B** beside Save copy or press **A** on the pedalboard.

1. A holds the current preset. B begins as a copy. Select B and load **CRUNCH** from the Library. Each side has its own complete chain. Click a card or press Tab to switch.
2. Choose **Dry takes** for the file from chapter 13 or press **Y** for the latest dry take recorded this session. Start monitoring. Return plays or pauses, **O** loops and **F7** switches sides.
3. Press **N** to enable **Match loudness**. Reference plucks or up to six seconds from the start of the dry file help estimate loudness. The louder side is turned down. Very short or silent material can leave the reading blank.
4. Press **Esc** to edit the selected side. To finish, return to comparison and choose **Keep selected…** or press **C**. Confirmation discards unsaved edits on the other side. Save both first if you want to keep them.

> **Quieter after comparing**　Check whether matching is still on. Press N to toggle it. It affects monitoring only. The two parallel signal paths inside one preset are a separate feature, covered next.

[Back to contents](#contents)

## 16 Split a bass sound across two paths

![BASS DI blends compression and EQ on A with overdrive and an amp on B. This earlier screenshot shows 30%. The new default is 25%.](screenshots/desktop/en-routing.webp)

_BASS DI blends compression and EQ on A with overdrive and an amp on B. This earlier screenshot shows 30%. The new default is 25%._

**Keep the low end clear and add grit higher up.** Finish the comparison, select **Factory → BASS DI**, then click **Routing** or press **W**.

1. Trace the two lines to the right. Both initially receive the full signal. Reduce **B mix** to 15%, click **Apply** and play the same line. Listen for less overdrive.
2. Open Routing again, enable **Crossover**, try `200` Hz and apply. Lows go to A and highs to B. Compare with `⌘Z`. Treat 200 Hz as a starting point.
3. **Shared from A** places the first few pedals before the split. The left **Move merge** arrow moves the last unshared effect on A to the start of POST. The right arrow reverses that move.
4. Each path has its own return level, pan, delay and polarity. Leave these at their defaults for this exercise. Save a copy when you like the result.

> **No audible difference**　The diagram previews edits. Click Apply to hear them. Esc discards unapplied changes. If B is empty, add a pedal there or start with BASS DI or DUAL.

[Back to contents](#contents)

## 17 Try a NAM model or cabinet IR

![V30 4x12 is selected in STRIKE. The target says Replace V30 4x12. Audition and Apply sit at the lower right.](screenshots/desktop/en-asset.webp)

_V30 4x12 is selected in STRIKE. The target says Replace V30 4x12. Audition and Apply sit at the lower right._

A **NAM model** captures how an amp or another device responds. Its file ends in `.nam`. A cabinet **IR** captures the sound of a cabinet and microphone setup in a short impulse-response WAV. Factory sounds work without either file.

1. For a cabinet swap, save your sound, load **STRIKE** and select **V30 4x12**. Open the Presets menu in the Library and choose **Cabinet IRs**. Choose **NAM models** for an amp model.
2. Choose a local file or click **Import…** below the chain. Import checks the file and copies it to the library. The current tone stays active and existing files are protected.
3. Check the target. An outline indicates replacement and a gold bar marks insertion. Use the arrows to move the target, or switch between **Insert instead** and **Replace instead**. Start with replacement if you already have a cab.
4. With LIVE on, enable the target pedal and turn off mute and bypass. Click **Audition**. Play a phrase. Press Esc to revert or Return to keep it. To skip the audition, click **Apply**. Save the preset.

> **File missing next time**　Presets refer to external assets. Back up the models and IR files with them. Use Practice → Open for a song WAV. A song is unsuitable as a cabinet impulse response.

[Back to contents](#contents)

## 18 Switch scenes within a song

![Clean, Rhythm and Lead share one set of effects. The colored segments indicate enabled pedals.](screenshots/desktop/en-scenes.webp)

_Clean, Rhythm and Lead share one set of effects. The colored segments indicate enabled pedals._

A **preset** defines the effects. A **scene** recalls settings and switches for those effects. You can cover a verse, chorus and solo with one preset.

1. Load CLEAN and choose **••• → Scenes** beside Save copy or press **V**. When all three slots are empty, choose **Create trio** or press **D**.
2. On this page use **1**, **2** and **3** to hear Clean, Rhythm and Lead. Clean bypasses drive and time effects. Rhythm keeps the current settings. Lead enables existing time effects. A locked input overrides scene trim.
3. To give the solo more echo, recall scene 3. Press **V** to return to the board and raise Twin Echo’s Mix. Press **V** again. Select slot 3 with the arrows, press **W** and confirm the replacement. Save the **entire preset**.
4. During a song, recall scenes with **F10**, **F11** or **F12**. In Scenes, **P** toggles **Effect trails** so an outgoing delay or reverb can decay naturally. Comparison keeps both sounds isolated.

> **Recall or store**　Clicking an occupied scene recalls it. To store an edit, use the arrows and W. All scenes share the routing structure, external files and MIDI assignments.

[Back to contents](#contents)

## 19 Build a setlist for a performance

![The running order is on the left and the selected chain is on the right. A green marker identifies a matching sound.](screenshots/desktop/en-songs.webp)

_The running order is on the left and the selected chain is on the right. A green marker identifies a matching sound._

A **setlist** holds snapshots of complete sounds, including scenes and unsaved adjustments. Prepare the sequence so you can change songs without searching.

1. Select **CLEAN** in the Library. Choose **••• → Setlist** beside Save copy or press **D** on the board. Choose **Add current** or press **W**. The first entry appears.
2. Load **CRUNCH** from the Library and add it. Repeat for **LEAD**. You should see three entries and a summary of the selected A, B and POST paths.
3. Click a row or use the up and down arrows to inspect it. Choose **Up** or **Down** or use left and right to reorder it. Selection and reordering let you keep playing the current sound.
4. Press Return or click **Load** to recall the snapshot. Page Up and Page Down move through the sequence and wrap at the ends. Delete asks for confirmation and only removes the entry.

> **After editing a source preset**　An older snapshot retains its sound. Add the updated sound, move it into position and remove the old entry. The session stores up to 24 entries or 1 MiB. Keep referenced models and IRs available.

**Stage**　Press **F2** to open Stage, then **F** for full screen. Press **1–3** to recall stored scenes or tap a pedal to toggle it. Use **←** or **→** or unassigned MIDI CC 93 and 94 to step through the setlist. **K** toggles the click. Use **H** to tap the tempo. Press **T** to tune silently, then **T** again to return.

[Back to contents](#contents)

## 20 Find files and share a sound with a plug-in

![Choose Plugin slots… from the arrow next to Save copy or press ⌘P. The four user slots are U01 through U04.](screenshots/desktop/en-slots.webp)

_Choose Plugin slots… from the arrow next to Save copy or press ⌘P. The four user slots are U01 through U04._

**Find a sound**　Choose a category in the Library. Use Local, ★ or Recent. Press `⌘F` to search the current tab, Return to open the first result or Esc to clear the search. After adding files in Finder, click the refresh arrow at the top of the Library.

**Manage preset packs**　Open **Library → Presets → Packs → Import ZIP** and confirm the name and count. Place up to 512 self-contained RiffLumen preset JSON files at the ZIP root or in one folder. Hardware formats and presets requiring external NAM or IR files are unsupported. Import the same folder name again to update it. Flat packs use the ZIP filename. Updates and removals move the old folder into `Pack Backups` in your library. Use **Save copy** for edits. Installing a pack leaves MIDI program numbers unchanged.

**Preview before loading**　Stop monitoring and playback. Choose a pack and combine instrument, style and text filters. The app estimates tags from preset names and active effects. Click a name in Packs to prepare the comparison or click ▶ to loop it. The app matches playback loudness using reference plucks or up to six seconds from the start of a loaded dry reamp take. Your edits and saved levels stay intact.

**Compare sounds**　A starts with the current board and B holds the candidate. Press `Tab` to switch in sync and `←` or `→` to change candidates. Choose **Use B as next A** to compare it with another preset. Click ★ to favorite, **Load B** to apply or `Esc` to close. Elsewhere in the library, clicking a name still loads it and ▶ previews it.

**Find files**　In Finder press `⇧⌘G` and enter `~/.local/share/rifflumen`. If you set a custom library or XDG data directory, use that location instead.

| Folders | Contents |
| --- | --- |
| `presets`&emsp;`models`&emsp;`cabs` | Local presets&emsp;NAM models&emsp;cabinet IRs |
| `tracks`&emsp;`takes` | Backing files you add&emsp;recordings and loop exports |

**Share a sound**　If the RiffLumen plug-in is installed in your recording app, load a sound on the desktop. Press `⌘P`, choose an empty slot and click **Write here**. Use the same library and slot number in the plug-in. Replacing an occupied slot requires confirmation.

> **Keep a separate copy**　Writing a slot leaves unsaved edits in the editor. Use Save as for a library preset. If a slot is unavailable, check its files and click Refresh.

[Back to contents](#contents)

## 21 Control an effect with a MIDI pedal

![Select a target on the left. Set its CC number and pedal travel on the right. You can enter a CC while disconnected.](screenshots/desktop/en-midi.webp)

_Select a target on the left. Set its CC number and pedal travel on the right. You can enter a CC while disconnected._

**MIDI sends control messages.** Leave your instrument connected to the audio interface. A CC message carries a control number and a value. Skip this chapter if you have no controller.

1. Connect the controller. Choose **••• → MIDI** beside Looper or press **F5**. Click the refresh arrow and choose the port under MIDI input. The app listens on all channels.
2. Try a footswitch first. Select Twin Echo → **Effect switch**. Press **Z** to learn and operate the switch. Look for a CC number. Press and release the switch, checking the pedal light. Esc cancels learning.
3. For an expression pedal choose **Mix** and learn its control. Set the **Current value** slider to the lower end and click **Heel**. Set the upper end and click **Toe**. Test the travel and save the preset.
4. **Set CC…** accepts numbers from 0 to 119. **Unassign** removes a mapping. If nothing happens, confirm the port, close dialogs and check that the controller sends CC messages.

> **Numbers to remember**　64 is the press threshold. When unassigned, CC 90, 91 and 92 record, stop and undo in Looper. CC 93 and 94 step through Setlist. Raw Program Change numbers 0–9 recall factory sounds and 10–13 recall U01–U04.

[Back to contents](#contents)

## 22 Trace a missing or unexpected sound

**Lower your listening level first.** Pause backing and dry playback. Save edits and export any loop before testing factory CLEAN. Change one thing at a time and pluck the same string after each step.

### When you hear nothing

| Check in order | What to try |
| --- | --- |
| Still STOPPED | Select IN and OUT. Click Monitor. In macOS System Settings → Privacy & Security → Microphone, check the app’s permission and reopen it if needed. |
| LIVE with no IN movement | Check the instrument output jack, instrument volume and INST mode. Look at the interface signal light. Check the input channel and try another cable. |
| IN moves but OUT is low | Unmute. Press B on the board to compare. If bypass helps, check gates, the volume pedal, preset output and input trim in chapter 06. |
| POST moves but headphones are silent | Press K in Practice and check for a nonzero click volume. If you cannot hear that either, check the OUT pair, playback mix, headphone knob, speaker power and cables. |

### When you hear the wrong sound

- **Double notes or a very short echo**　Mute with M and pluck again. If amplified notes remain, turn off direct monitoring or another app’s input monitoring. Unmute and listen through one path.
- **The recording plays but the instrument does not**　Check for Reamp in the top bar. Pause the dry take in Practice to bring back live input.
- **Level or tone changed**　Check the channel, loudness matching, preset output and GR. Press F4 to check locks and Input EQ. See chapters 09–10.
- **Clicks or dropouts**　Press F9 and check whether XRUN increases with each interruption. Note the device, preset and counts. Close other audio tasks, then try CLEAN with the same interface for input and output.

> **Before quitting**　Finish the recording, export any loop, save the sound and press Space to stop monitoring. On the next launch start with the channel checks in chapter 03.

[Back to contents](#contents)

## 23 Shortcut reference and first practice session

**Check which page is open.** Choose **••• → Keyboard shortcuts** beside Looper or press `F1` for help. If a shortcut does nothing, leave the search box, menu or dialog with Esc. Try holding `fn` with a function key on Mac.

| Page | Controls |
| --- | --- |
| Board | Space monitor&emsp;M mute&emsp;B bypass&emsp;T tuner&emsp;− and + Master |
| Editing | Return toggle&emsp;⌘D duplicate&emsp;Delete remove&emsp;⌘Z undo&emsp;⇧⌘Z redo |
| Library | ⌘F search&emsp;⌘S save copy&emsp;⇧⌘S save as&emsp;⌘P plug-in slots |
| Practice J | L open&emsp;Return play or pause&emsp;A mark start&emsp;B mark end&emsp;O loop&emsp;C clear&emsp;K click |
| Recorder | R start or finish&emsp;Y in Practice reamps the last take |
| Looper U | Return record, play or overdub&emsp;P stop&emsp;W export&emsp;D drums&emsp;Y undo layer |
| Studio | F4 locks, instruments and audio format&emsp;F9 meters&emsp;G measure |
| Sounds and stage | A compare on board&emsp;W routing&emsp;V scenes&emsp;D setlist&emsp;F5 MIDI |

### Choose a starting sound

- **CLEAN** and **GLASS** for clear attacks. Try **CRUNCH**, **STRIKE** and **HEAVY** for different kinds of grit.
- **LEAD** for melody, **SPACE** and **SWELL** for long tails and **BASS DI** and **DUAL** for parallel paths.

### Your first ten minutes

1. Connect, start monitoring and check for a single listening path with M. Tune each string.
2. Enable Twin Echo on CLEAN. Save a copy, switch away and load your saved sound.
3. At 80 BPM, record four bars with R. Replay the dry take through two sounds, then listen to the wet recording.

> **Finish line**　You can control when the app makes sound, recall your edits and hear both the original performance and the processed recording from a single take.

[Back to contents](#contents)
