# Ampero II Stomp

RiffLumen prefers an eight-channel Ampero II Stomp when detected. It selects CH 07 for the dry signal from the left input and CH 01–02 for the default headphone and main outputs. If your guitar is plugged into the right input, press **C** once to select CH 08. As inputs, CH 01–02 carry the device's processed chain A signal.

If you still hear amplified guitar through your headphones after pressing **M**, check hardware monitoring and other audio applications. To hear RiffLumen alone, change these settings on the device.

1. Check that `GLOBAL → USB Audio → OUTPUT SOURCE` is set to `USB OUT 1/2`.
2. Set `GLOBAL → I/O → OUTPUT SOURCE` to `USB Only`. This affects the main outputs too. Restore `Normal` when playing without a computer. The hardware bypass also bypasses USB audio.

See [pages 60–63 of the Hotone manual](https://res.hotoneaudio.com/prod/support/Ampero%20II%20Stomp_Online%20Manual_EN_Firmware%20V2.5.0.1785405982280.pdf#page=63). RiffLumen selects audio channels within the application and leaves hardware settings untouched.

Use the [offline converter](ampero-conversion.md#factory-bank) to recreate A00-1 through A32-3 in your local library or convert your own saved patches. The converter runs without a connected pedal.

## STRIKE preset

Press **5** to recall STRIKE and **X** to inspect its eight blocks. The built-in preset runs without an Ampero, a NAM model or an external IR.

```sh
cargo run --release -- --strike
cargo run --release -- --strike --render dry.wav strike.wav --stereo
cargo run --release -- --strike --nam head.nam --ir cabinet.wav
```

STRIKE follows the block order, switch states and knob values of factory preset A00-1 “Ampero Strikes!” from Ampero II Stomp firmware V2.4.0 and V2.4.1. Both versions had identical preset data. The hardware wraps a serial path onto a second row. In RiffLumen, B runs in parallel, so STRIKE leaves B empty and routes A directly to POST.

| Original slot | RiffLumen block | Default settings |
| --- | --- | --- |
| A1 | Custom Gate | Internal detection, Threshold 35, Attack 25, Release 60 |
| A2 | Magic Wah | **Off**, Range 50, Q 50, Volume 50, Position 100 |
| A3 | Green Drive | **On**, Gain 0, Tone 80, Volume 60. Even at minimum gain it tightens the lows and boosts the mids. |
| A4 | Brit 2204 | Gain 50, Presence 60, Master 50, Bass 50, Middle 30, Treble 50 |
| A5 | V30 4x12 | Volume 50, low and high cuts off |
| A6 | Volume | 100, before delay and reverb |
| B1 → POST 1 | Dual Delay | 120 BPM, left/right feedback 30/40, cross-feedback 10 in each direction, low cut 400 Hz, high cut 10 kHz, Mix 13, Level 50 |
| B2 → POST 2 | Concert | Pre-delay 60 ms, Decay 45, Low Damp 75, Hi Damp 50, Mod 50, Mix 18 |

The editor's sync indices suggest quarter notes on the left and dotted eighth notes on the right. At the default tempo these are 500 ms and 375 ms. Changing Dual Delay's Tempo updates both times. The practice metronome has its own tempo. Delay and reverb tails fade out when bypassed.

On the board, **DRIVE** adjusts amp Gain and **TONE** adjusts Green Drive's Tone. **AMBI** displays delay Mix and adjusts delay and reverb together in a 13-to-18 ratio. Press **E** to toggle both, **B** to compare the dry signal or **X** to edit each block independently.

### Differences from the hardware

The original uses Marshell 800 and Dizzle 4x12 B. The editor's enumerated values suggest a Con 87 microphone at the Center position. RiffLumen uses an independently implemented British 2204-style head and a synthetic V30 4×12 cabinet response. It treats the cutoff endpoints 19 and 20001 as off.

The control curves, distortion and ambience algorithms are approximations. They have yet to be calibrated by reamping the same dry take through the hardware. STRIKE includes +3 dB of preset compensation. Changing presets preserves the monitor's master level.

Use `--nam` to replace the head, ideally with an amp-only model. Use `--ir` to replace the cabinet with the initial level calculated by the library. You can combine both options. If the NAM already includes a cabinet, bypass V30 4x12 in the chain to avoid filtering twice.

### Compare versions with one dry take

Use a mono 48 kHz dry guitar recording peaking around −12 dBFS, a 128-frame buffer and 0 dB of input and master gain. If you exported an older STRIKE JSON, the current version can still load it. The legacy British 800, Tone, Tape Echo and Room blocks retain their original processing.

```sh
cargo run --release -- --preset old-strike.json --buffer 128 --render dry.wav old.wav --stereo
cargo run --release -- --strike --buffer 128 --render dry.wav new.wav --stereo
```

Align the two files in a DAW, select the same passage and match integrated loudness using playback gain. Compare the low end of palm-muted notes and the attack of single notes. Then listen to echoes and reverb in each channel after you mute the strings.
