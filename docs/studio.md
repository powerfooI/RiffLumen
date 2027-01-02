# Studio settings

In RiffLumen Desktop press **F4** or click the lower left block next to the meters. From any settings tab, press **Esc** to return to Studio settings and **Esc** again to return to the pedalboard. To close settings in one step, press **F4** or click **×**.

These preferences belong to your local session. Presets, plugin slots and shared packs keep the underlying board.

## Global locks

1. Start with a familiar preset. Turn on a switch to hold its settings. Move a slider to adjust the held value. The footer shows the matching instrument name or the active lock count.
2. Switch presets, scenes or A/B sides. The held controls stay in effect. Saving a preset keeps its own pedal settings. Changes to a replaced pedal become audible when you release the lock.
3. Turn off a switch or choose **Release all** to return those controls to the preset. The instrument EQ stays active until you choose **Instruments → Flat**. **Bypass** temporarily skips both the EQ and locks.

| Control | What you hear |
| --- | --- |
| Input trim | Replaces the preset input gain. The input slider and calibration in F9 adjust this value while locked. |
| Noise gate | A single gate on the incoming instrument, before transpose and preset trim. Replaces Noise Gate and Custom Gate pedals. |
| Transpose | Pitch shift before the rack. Use 100% mix to change tuning. Start at −2 st for a whole step down. |
| Doubler | A single stereo delay after the rack. Width controls the right channel delay. Start at 18 ms and 35% mix. |

Each effect starts with the first enabled pedal of the same type or its standard settings. Transpose starts at unison if absent. Custom Gate uses different controls, so locking the gate on a Custom Gate board starts with standard Noise Gate settings. The global stages have fixed positions. Locking an effect can change its sound if the original pedal was in a different position or on a parallel branch. The dry recording, tuner, backing track and metronome remain independent.

## Audio format

Open **F4 → Audio format**. The upper left value is the applied format. The highlighted buttons and time per block preview your selection.

1. Choose 44.1, 48 or 96 kHz and 64, 128, 256 or 512 frames. Start at 48 kHz with a 128-frame buffer. Use the sample rate expected by the active NAM model.
2. Check both device indicators. RiffLumen reads advertised ranges at device discovery. An unknown range needs verification when the stream starts. Even an advertised combination can fail when another app controls the device.
3. Finish recording and save any loop before changing format. With a loop in memory, stop monitoring after exporting it. Choose **Apply** while stopped or **Stop & apply** while monitoring. RiffLumen prepares the rack on a worker first. A model error leaves the previous format, board and stream intact. Successful changes leave monitoring off. Press **Esc** to discard a pending change or **Defaults** and **Apply** to restore the starting format.
4. Start monitoring and check **F9**. For example, a 128-frame block at 48 kHz gives the processor about 2.67 ms. Total round-trip latency also includes device and queue delays. Try 256 frames if XRUNs increase.

The desktop and terminal restore the last applied format from the session. Explicit terminal `--rate` and `--buffer` options override their respective saved fields. Plugin instances follow the host.

## Instrument profiles

Use **F4 → Instruments** to save up to 32 guitars or basses in the current library. Each profile has its own input trim, compensation EQ and global locks. You can also link a default preset and keep a private chain for the same instrument.

For a walkthrough with two guitars, see chapters 09–10 in [English](desktop-guide.md#09-save-input-and-eq-for-each-guitar) or [简体中文](desktop-guide.zh-CN.md#09-为每把琴保存输入和-eq).

### Set up a guitar

1. In **F4 → Global locks**, turn on **Input trim**. With monitoring on and bypass off, press **F9**, then **G**. Play for three seconds at your usual intensity. Choose **Set input** to apply the suggested trim or adjust it manually. Lock the gate, transpose or doubler if you want that setting to follow the guitar.
2. Open **F4 → Instruments**. Adjust **Input EQ** while listening. The 120 Hz and 5 kHz shelves control the low and high ends. The 400 Hz and 1.6 kHz bands shape the mids. Each slider covers ±12 dB. Start with small changes, such as −2 dB at 400 Hz for a pickup that sounds too thick. Double-click a slider to reset it or choose **Flat** to reset all four.
3. Click **Save new** and enter a unique name of up to 48 characters. This activates the profile and holds the current input trim even if it was unlocked. New profiles start in **Keep tone** mode. Profiles created before input EQ was added start with flat EQ and no linked sound.

The upper panel always controls the live input. The EQ runs before the gate, transpose and pedalboard. It uses no pedal slots and stays in place across preset changes. **Bypass** skips it. **Global locks → Release all** leaves the EQ in place. Use **Flat** to clear it. In the terminal, **Ctrl+G** clears both the live EQ and global locks. The saved profiles stay intact.

### Edit one guitar without changing another

The top sliders change what you hear. Clicking a name in the list changes the details on the right. Check that name before you confirm a save.

| What you want to keep | Action |
| --- | --- |
| Another guitar with its own settings | Choose **Save new** and give it a different name. To start from scratch, release the locks and reset the EQ before calibrating. |
| New trim, EQ or lock settings for an existing guitar | Choose **Update input & EQ**. The preset link and private chain stay intact. |
| Changes to the board for this guitar alone | Choose **Save chain** and confirm. This replaces the private copy for the inspected guitar. |
| Changes for every guitar linked to a local preset | Save the modified local preset with **Overwrite**. Linked profiles pick it up the next time you load them in **Preset** mode. |

### Choose what happens on Load

Click a name to inspect its saved settings without changing the sound. In the details panel, choose **On recall**. Linking or saving a chain selects that mode automatically. Click **Load** beside the guitar to apply its input settings and the selected mode together.

| Mode | Setup | What you hear on Load |
| --- | --- | --- |
| Keep tone | Available immediately | The current board with this guitar’s input, EQ and locks. Unlocked effects follow the board. |
| Preset | Select a factory or local preset in the library, then click **Link current**. | The latest saved version of that preset. Save any edits you want to include first. Renaming the preset in RiffLumen updates the link. |
| My chain | Edit the board, return to **Instruments**, select the guitar and click **Save chain**. | An independent snapshot of A, B, POST, routing, scenes and controller assignments, including unsaved edits. Choose **Save chain** again to replace it. |

Changing modes keeps both saved choices. Only the selected mode runs when you click **Load**. Master volume, audio devices and sample rate stay unchanged. **Active** means the current input settings match the profile. You can still switch to a different board while that badge is visible.

### If a sound does not load

- **Link current is dimmed.** Select a factory or local preset in the library. After loading a private chain, use **Save copy** first if you want to turn it into a library preset.
- **The wrong sound loads.** Check **On recall** and the selected guitar name. Linking a preset or saving a chain switches the mode for the next load.
- **A model or cabinet is missing.** Keep referenced NAM and IR files available. If preparation fails or you press **Esc** during loading, the previous sound and input settings stay in place. Use **Keep tone** to load the guitar while repairing a missing link.

Use **×** beside the link or snapshot to remove it. Removing the option selected for recall switches the profile to **Keep tone**. Deleting a profile leaves the current sound and original files in place.

## Four-band parametric equalizer

Click **+** on **POST** and choose **4 Band PEQ** to shape the combined sound. To change only one path, add it to **A** or **B** instead. The new pedal starts flat with both cuts off. The existing single-band **Parametric EQ** stays available.

1. Click **B1** through **B4** or a colored point. Drag left or right to choose a frequency from 20 Hz to 20 kHz. Drag up or down to boost or cut by up to 18 dB. One **⌘Z** undoes the whole drag.
2. Set **Q** to control the width. Start at 1.0 for a broad adjustment. Raise it to isolate a narrow resonance. Click a number to type an exact value. Q runs from 0.2 to 10.0 in steps of 0.1.
3. Open **Cuts** to roll off lows below 20–2,000 Hz or highs above 2,000–20,000 Hz. Both filters have a 12 dB per octave slope. Try a low cut at 75 Hz and a high cut at 9,000 Hz, then toggle the pedal to compare. Type **OFF** or double-click a cut knob to disable it.
4. The gold line shows the combined filter response within the visible ±18 dB range. Each point shows its own band setting, so overlapping bands and cuts can move the line away from a point. Check the output meter when boosting several bands.
5. Use **Save copy** to keep the settings in a preset. All 14 controls support scenes and MIDI mapping. In the terminal, press **X** and look for **4 Band PEQ** (or **PEQ4**) in the Tone column. A Q value of 10 in units of ×0.1 means 1.0.

## Dual cabinet IRs

Choose **Cabinet IRs** in the library. Check the lane and Insert or Replace setting, then open **Dual IR**. If a WAV was already selected it starts on A. Select each channel before choosing a file in the library or importing a WAV.

- Set the level, stereo balance and delay in samples. **Ø** reverses polarity. **Align peaks** delays the earlier strongest tap to match the later one before adding your delays. Listen for cancellations and adjust manually if needed.
- Blend is linear. Mute keeps the other channel at its current share. Solo isolates one channel at full share and overrides mute. These choices also affect the exported sound.
- **Audition** renders the current settings on a worker. Listen with monitoring on. Esc discards the preview and Return keeps it. **Apply** loads the result in one undo step. **Export WAV** writes a new stereo float IR under **Cabinet IRs** without changing your board. The combined impulse including delays must fit in two seconds.
- Playback uses an ordinary Cabinet IR pedal with the usual initial trim. The latest 32 mixes keep editable settings in this local library. Reopen the generated file and select **Dual IR** to revise it. Keep both source files for editing. Other machines only need the mixed WAV for playback.

### Place virtual microphones

Open **Dual IR → Microphones**. Select **IR A** or **IR B**, choose 1×12, 2×12 or 4×12 and a microphone type. Drag the mic horizontally from center to edge and vertically to change distance from 0 to 40 cm. Fine-tune with the sliders. The cabinet models synthesize a response including distance loss, travel time and a reflection. Each channel has its own placement.

The graph previews the combined stereo response, relative to its strongest displayed frequency over a 48 dB range. Choose both sources or solo the channel you are editing. Use the arrows to cycle through the filtered list of WAVs. Loading a WAV replaces the active model with a fixed response. Return to **Mixer** to set the blend and check the result with **Audition**.

## Browse and audition NAM models

Select **NAM models**. Search by filename, architecture, rate, gear, creator, tone or tags. **Tags** stores your own labels locally, leaving the NAM file unchanged. The panel shows the reported calibration in dBu and RMS level in dBFS when present. These describe the capture. Check your own input with F9. Unknown metadata stays unclassified. A Full Rig warning means another enabled cabinet follows the target. Review the chain before applying.

Use the arrows to step through search results. With monitoring on, choose **Match level** before **Audition** to measure the complete candidate with reference plucks and your current global locks. Only the audition is attenuated toward −21 LUFS. There is no boost for a quiet candidate. Check the displayed attenuation and lower the master before keeping a loud candidate. The preview adjustment ends on Keep or Esc.

During audition, use left and right to hear other models. Known rate mismatches are skipped. Esc returns to the initial sound. Return keeps just the selected model in one undo step. A model that fails preparation leaves the last playable sound in place.

### Spectrum and band listening

While monitoring, select a **4 Band PEQ**. The blue and mint traces show the signal immediately before and after this pedal. Both use a −90 to 0 dBFS vertical scale. The gold curve uses the ±18 dB filter gain scale. **Hold** retains the highest output values in purple. Turn it off to clear the peaks. Analysis uses a 4,096-sample Hann window on a separate worker while the editor is visible.

Pick **Bell**, **Low shelf**, **High shelf** or **Notch**. A notch rejects its center frequency, so only frequency and Q are shown. In **Cuts**, click each slope to cycle between 6, 12 and 24 dB/octave. Shapes and slopes are preset settings shared by that pedal across scenes. Old presets start with four bells and 12 dB/octave cuts.

**Solo** isolates a band around the selected frequency at the monitor output. It uses that band's Q and leaves wet recordings and the backing track untouched. Leaving the EQ editor ends solo.

## Match a reference tone

1. Record a dry guitar passage (DI), then send **that exact recording** through the reference amp, model or effects chain. Save its processed output as a second WAV. Use the same start point, with less than half a second of timing difference. Both files must be mono or stereo, 0.5 to 30 seconds long and at the sample rate shown in **F4**. Pick a passage with a few different notes and chords.
2. Choose a preset close to the target. Press **A** to open **Compare**. A new pair starts with the same sound on both sides, with B selected. If a pair already exists, choose the side you want to edit. The other side stays intact.
3. Open **Tone Match**. Check **Dry performance** and **Target recording**, then click **Analyze**. The dry input defaults to the current reamp source or a recent take. The worker renders the selected preset with the current global locks. Master level, bypass and A/B monitor compensation are excluded. Press **Esc** to discard a pending result.
4. Read the graph from 31 Hz to 16 kHz. Each point shows the share of total energy in one octave, in dB. The blue trace shows the original, purple shows the target and gold shows the correction. **Weighted error** compares the ten bands with less weight on quiet bands. Lower is closer. A positive offset means the reference arrived later. Negative correlation can indicate reversed polarity. If alignment fails, check that both files contain the same performance with enough signal.
5. **Apply to B** (or **Apply to A**) updates only the selected side in a single undo step. If the measured error improves by more than 0.05 dB, the app appends a **4 Band PEQ** to POST. Otherwise only the level may change. Each bell is limited to ±6 dB. The output adjustment follows integrated loudness up to ±6 dB, with extra attenuation when needed for 1 dB of peak headroom on this passage. Existing scenes keep their previous levels and bypass the new EQ until stored again.
6. Lower the monitor volume. If needed, click **Load DI** to use the matched dry recording. With monitoring on, loading starts playback. Otherwise press **Space** to start monitoring, then **Return** to play. Turn bypass off and use **F7** to compare sides. **N** toggles separate monitor loudness matching. Use **⌘Z** on the edited side to undo, or **Keep side** to finish the comparison. Select the new POST pedal to fine-tune it and save a copy.

The match estimates a static frequency balance and level for the selected recording. A similar curve can still sound different in attack, distortion, compression, modulation and room response. Try another passage before saving.
