# STRIKE and preset conversion

Use the [offline converter](ampero-conversion.md#factory-bank) to recreate Ampero II Stomp presets A00-1 through A32-3 in your local library or convert your own saved patches. The converter runs without a connected pedal.

## STRIKE preset

In the [desktop app](desktop-guide.md#02-find-your-way-around), choose **Presets → Factory → STRIKE** and click any of the eight blocks to inspect its controls. In the [terminal app](tui.md), press **5** to recall STRIKE and **X** to edit the chain. The built-in preset runs without an Ampero, a NAM model or an external IR.

```sh
cargo run --release -- --strike
cargo run --release -- --strike --render dry.wav strike.wav --stereo
cargo run --release -- --strike --nam head.nam --ir cabinet.wav
```

STRIKE follows the block order and switch states of factory preset A00-1 “Ampero Strikes!” from Ampero II Stomp firmware V2.4.0 and V2.4.1. Both versions had identical preset data. The hardware wraps a serial path onto a second row. In RiffLumen, B runs in parallel, so STRIKE leaves B empty and routes A directly to POST.

| Original slot | RiffLumen block | Default settings |
| --- | --- | --- |
| A1 | Custom Gate | Internal detection, Threshold 35, Attack 25, Release 60 |
| A2 | Magic Wah | **Off**, Range 50, Q 50, Volume 50, Position 100 |
| A3 | Green Drive | **On**, Gain 0, Tone 80, Volume 60. Even at minimum gain it tightens the lows and boosts the mids. |
| A4 | Brit 2204 | Gain 50, Presence 60, Master 50, Bass 40, Middle 45, Treble 50 |
| A5 | V30 4x12 | Volume 50, low and high cuts off |
| A6 | Volume | 100, before delay and reverb |
| B1 → POST 1 | Dual Delay | 170 BPM, left feedback 30, right feedback 40, cross-feedback 10 in each direction, low cut 400 Hz, high cut 10 kHz, Mix 10, Level 50 |
| B2 → POST 2 | Concert | Pre-delay 60 ms, Decay 45, Low Damp 75, Hi Damp 50, Mod 50, Mix 14 |

STRIKE uses the editor's 170 BPM tempo. The left quarter note takes about 353 ms and the right dotted eighth takes about 265 ms. A new standalone Dual Delay still starts at 120 BPM. Changing Dual Delay's Tempo updates both times. The practice metronome has its own tempo. Delay and reverb tails fade out when bypassed.

On the terminal board, **DRIVE** adjusts amp Gain and **TONE** adjusts Green Drive's Tone. **AMBI** displays delay Mix and adjusts delay and reverb together in a 13-to-18 ratio. Press **E** to toggle both, **B** to compare the dry signal or **X** to edit each block independently.

### Differences from the hardware

The original uses Marshell 800 and Dizzle 4x12 B. The editor's enumerated values suggest a Con 87 microphone at the Center position. RiffLumen uses an independently implemented British 2204-style head and a synthetic V30 4×12 cabinet response. It treats the cutoff endpoints 19 and 20001 as off.

Two simultaneous USB comparisons of dry guitar and A00-1, one with delay and reverb bypassed on both sides, guided the factory settings. STRIKE uses +18 dB of input trim before the drive stages and −4 dB at the output. The lower bass, stronger mids and reduced delay and hall mixes compensate for differences in the native models. The comparisons measured the entire chain. Individual blocks can still sound different.

Start with MASTER at 0 dB. A large boost can push the monitor into continuous limiting and make echoes compete with the pick attack. During heavy overload the output limiter recovers more slowly to preserve the balance. The −1 dBFS ceiling still applies. Saved presets keep their original settings. Recall factory STRIKE to try the new sound.

Use `--nam` to replace the head, ideally with an amp-only model. Use `--ir` to replace the cabinet with the initial level calculated by the library. You can combine both options. If the NAM already includes a cabinet, bypass V30 4x12 in the chain to avoid filtering twice.

### Compare versions with one dry take

Use a mono 48 kHz dry guitar recording peaking around −12 dBFS, a 128-frame buffer and 0 dB of additional gain at the interface and monitor. If you exported an older STRIKE JSON, the current version can still load it. The legacy British 800, Tone, Tape Echo and Room blocks retain their original processing.

```sh
cargo run --release -- --preset old-strike.json --buffer 128 --render dry.wav old.wav --stereo
cargo run --release -- --strike --buffer 128 --render dry.wav new.wav --stereo
```

Align the two files in a DAW, select the same passage and match integrated loudness using playback gain. Compare the low end of palm-muted notes and the attack of single notes. Then listen to echoes and reverb in each channel after you mute the strings.
