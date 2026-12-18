# RiffLumen Lab

Build with `cargo build --release --locked -p rifflumen-lab`. The tool works offline and never opens a device. Use a new output directory for each run.

## Calibrate with a common performance

```sh
target/release/rifflumen-lab probe probes
target/release/rifflumen --strike --render probes/plucks.wav strike.wav --stereo
target/release/rifflumen-lab compare hardware.wav strike.wav comparison
open comparison/index.html
```

Use the **same** dry performance for both rigs. For example, reamp the 48 kHz plucks through A00-1 and record the stereo hardware return to `hardware.wav`. Keep both input gains fixed, leave room after the last note for the tail and avoid recording a second monitoring path. A personal dry guitar take works too. Use a 0.1–60 second mono or stereo WAV at a common sample rate from 32 to 192 kHz.

Lab searches ±500 ms around the strongest two-second reference segment using stereo waveform correlation. A positive offset means B is late. Different distortion, polarity, repetition and clock drift can confuse alignment. Check the attack and use `--offset 123` to specify the delay in samples or `--offset 0` for synchronized renders. The report retains the automatic estimate. Measurements use the common interval only.

- The HTML report and `report.json` show original sample peak, RMS, crest, gated integrated loudness, relative energy in ten octave bands and envelope timing. The two outer bands include frequencies beyond their nominal edges. These are differences in the recorded signals. They do not identify a transfer function or an exact knob setting.
- Rise and decay are estimates from a roughly 1 ms RMS envelope, most useful on a single isolated note. A cropped or sustained ending can leave decay unavailable.
- For harmonic distortion, run both rigs again with the steady `sine-1k.wav` probe and add `--tone 1000 --offset 0` after trimming leading silence. The estimate uses the center second and harmonics 2–10 below Nyquist. A guitar chord has its own harmonics and cannot measure THD this way.
- Use the two players to switch at the same position during playback. The 16-bit previews `a.wav`, `b.wav` and `ab.wav` use attenuation only, 1 dB sample headroom, and 5 ms edge fades. Matching uses LUFS when both readings are available, otherwise RMS. The source files stay untouched.
