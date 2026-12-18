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

## Offline buffer check

```sh
target/release/rifflumen doctor --strike --seconds 10 > doctor.json
target/release/rifflumen doctor --preset board.json --rate 48000 --seconds 1800 > long.json
```

This runs the live DSP on synthetic plucks for 1–1800 seconds of audio per buffer size, as fast as the CPU permits. It excludes device I/O, stream scheduling, practice mixing and the monitor limiter. The JSON records steady-state timings after 32 warm-up blocks, level before protection and frames exceeding the −1 dBFS ceiling. The first non-silent size with zero overruns and P99 below half the block budget is a candidate for later testing. Hardware latency and XRUN count remain null.

## Fit an editable candidate

```sh
target/release/rifflumen --strike --export-preset original.json
target/release/rifflumen-lab calibrate dry.wav reference.wav original.json fit
open fit/listen/index.html
```

Use the dry performance and a processed recording of that same take at the same sample rate. Choose a new output directory. Lab aligns the signals, searches a limited three-band EQ at 120, 800 and 3200 Hz, and checks the result against the original band error. An improving EQ is appended to POST. Output trim uses loudness or RMS with a sample peak check. Review `fit.json`, listen to both previews and inspect the copied `candidate.json` and rendered `candidate.wav`. The original preset stays unchanged.

An EQ fit cannot identify gain staging, dynamics or time-dependent behavior inside a hardware amp. Check another performance before keeping a candidate. An unreliable match or an out-of-range board can fail the fit. The listening comparison uses the same input limits as the regular comparison, including any rendered tail.

## Search and audition local files

```sh
target/release/rifflumen-lab assets "$RIFFLUMEN_HOME" auditions
open auditions/index.html
target/release/rifflumen-lab blend bright.wav dark.wav blend.wav 40 12
```

Replace `$RIFFLUMEN_HOME` with a library directory containing `models` and `cabs`. The new output folder contains a searchable local HTML page, `assets.json` and stereo previews. Each asset processes the same synthetic sequence on its own. A NAM uses its declared rate or the 48 kHz default. Cabinet previews run at 48 kHz. Costs are means per 128-frame block at the indicated render rate. Previews target −21 LUFS or an RMS fallback with a −1 dBFS sample ceiling and up to 18 dB boost. Files above 64 MiB and individual load errors are reported in the index.

The example uses 60% of the first impulse and 40% of the second, delaying the second by 12 samples. Negative offsets delay the first. Append `--invert` to reverse the polarity of the second impulse. Use equal rates from 32 to 192 kHz, a mix from 0 to 100, offsets within one second and a combined length of at most two seconds. The new WAV keeps both tails at their mixed levels. Exact cancellation is rejected.
