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

## Benchmark and check regressions

```sh
target/release/rifflumen-lab bench builtin builtins
target/release/rifflumen-lab bench ampero before
target/release/rifflumen-lab bench ampero after --baseline before/report.json
target/release/rifflumen-lab bench ./my-presets other --rate 44100 --block 64
```

`builtin` covers the ten included boards. `ampero` reads the installed Ampero II Stomp preset folder under the normal library root, including extra scenes. A directory selects its immediate JSON files. Invalid boards and non-finite output fail the run. Nothing is written to the library.

Use the same machine and a release build when comparing timing. The default is 48 kHz and 128 stereo frames. Each rack gets 32 warm-up blocks, a reset, then two seconds of synthetic plucks and two seconds of silence rounded up to whole blocks. The timer covers only `Rack::process`. The ranking reports mean, P99 and maximum processing time, late blocks, sample peak and integrated loudness. A late block here is an offline budget overrun. Device latency, XRUNs, the monitor mix, loading and live transitions need separate tests.

The optional baseline compares matching filenames at the same format. Added and missing presets, peak drift over 0.5 dB, RMS drift over 0.25 dB, loudness drift over 0.3 LU, band drift over 1 dB or more than two envelope bins differing by over 2 dB cause a non-zero exit **after** writing the report. Floors of −80 dB for levels, −55 dB for relative bands and −65 dB for envelope bins reduce sensitivity to tiny changes. Timing never gates tests. The workspace test checks a small reference of levels and bands for the built-in boards. Review intentional sound changes by ear before updating that reference.
