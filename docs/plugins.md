# Using RiffLumen in a DAW

The plug-ins share the Rust audio library and use the host's parameter controls. You can build the terminal application independently.

## Build the bundles

Run the following command from the repository root. You need Python 3, Rust and your platform's native build tools. On macOS, the Xcode Command Line Tools also build the AUv2 wrapper and sign the bundles locally.

```sh
python3 tools/bundle.py
```

The script writes to `bundles` under the Cargo target directory and leaves installation to you. On macOS it builds three bundles for the current CPU architecture with ad hoc signatures, without a developer certificate or notarization. On Linux and Windows it builds CLAP and VST3.

| Bundle | Per-user plug-in directory on macOS |
| --- | --- |
| RiffLumen.component | `~/Library/Audio/Plug-Ins/Components` |
| RiffLumen.vst3 | `~/Library/Audio/Plug-Ins/VST3` |
| RiffLumen.clap | `~/Library/Audio/Plug-Ins/CLAP` |

Copy the entire bundle to a directory your host scans, rescan and insert RiffLumen on a mono or stereo track. If you monitor through the host, turn off terminal monitoring to avoid hearing the signal twice. The host handles audio devices.

## Parameters and presets

- **Rig** selects factory presets 1–10 or user slots 11–14 (User 1–4).
- **Input** sets the gain before the board. **Tone**, **Delay** and **Room** follow the preset and start neutral. **Mix** blends dry and processed signals. **Output** defaults to −6 dB. **Bypass** preserves latency alignment.
- In the terminal, press **S**, use **Tab** to choose a user slot and press **Enter**. Create a new plug-in instance in the host to pick up changes. **F2–F5** in the terminal recall the same files. Switching the terminal language leaves rig numbers and host parameters unchanged.
- The shared directory defaults to `rifflumen/plugin` under the user data directory. The host needs access to the slots and any external models. To customize the location, set the same `RIFFLUMEN_HOME` for both processes. The terminal's `--home` option only affects that invocation.
- The first activation reads the four slot files. Host state now includes their preset definitions under `user_slots_v1`, including empty slots. Reopening a saved project with this state preserves edits even if a slot JSON changes or disappears. Projects saved before this field was added use the available slots when first loaded in a fresh instance. Insert a fresh instance to pick up a changed slot.
- External NAM and IR files are referenced by absolute path. Keep those files in place and review saved paths before sharing projects. Missing or invalid slots fall back to a pass-through board, with load failures reported on standard error. The plug-in prepares all racks during activation. The processing callback only reads host parameters and accesses prepared DSP state.

## Audio processing

The plug-in processes 64-frame blocks and reports a fixed latency of 64 frames. It supports mono and stereo, with the same number of inputs and outputs. The adapter buffers host blocks of other sizes. Supported sample rates range from 32 to 192 kHz. NAM models must match the project rate.

The standalone monitor limiter is absent from the plug-in path. Check your project levels before export.
