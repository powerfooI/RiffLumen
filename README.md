# RiffLumen homepage

[Live site](https://powerfooi.github.io/RiffLumen/) · [App source and guides](https://github.com/powerfooI/RiffLumen/tree/main)

GitHub Pages serves the root of the `gh-pages` branch. No build step or dependencies are required. Use a static HTTP server to preview changes, for example `python3 -m http.server 8000` from this directory. Use relative paths so that assets work under the project URL.

Use `?lang=en` or `?lang=zh` to share a specific language. Otherwise the page uses the visitor’s saved choice, then the browser’s primary language. Chinese locales use Simplified Chinese and all other locales use English. The switch also updates the desktop guide, screenshots and preset descriptions.

Choose a performance, then open the preset picker to compare the ten factory sounds. Use the arrow keys or type a name to highlight a preset, Enter or Space to apply it and Escape to cancel. Switching between Dry and Wet or selecting a preset keeps the position. Selecting a different performance starts at zero, keeping the selected preset, Dry/Wet state and play/pause state.

The primary download installs [RiffLumen 0.4.0 for Apple Silicon](https://github.com/powerfooI/RiffLumen/releases/tag/v0.4.0). The Packs tab shows a synchronized preview with the optional 99-preset ZIP installed. These unofficial recreations are independent of Hotone. The browser player retains the ten factory demos described below.

Keep the direct DMG, preset ZIP, release notes, guide links and source checkout command in sync in both languages. Run the checks in `.github/verify.mjs` after deploying.

## Recordings

Each Dry clip is a direct recording. The four original performances are dedicated to the public domain under [CC0 1.0](https://creativecommons.org/publicdomain/zero/1.0/). They remain separate from the site code's [license](LICENSE).

| Performance | Recording and author | Instrument and input | Source file for rendering |
| --- | --- | --- | --- |
| Rhythm | [Clean Strumming & Arpeggio](https://freesound.org/people/loudernoises/sounds/453384/) by loudernoises | Gibson Les Paul Junior, P90 into a Focusrite Saffire Pro 24 | [rhythm.mp3](https://cdn.freesound.org/previews/453/453384_5859881-hq.mp3) |
| Lead | [GuitarJam](https://huggingface.co/datasets/Julian-br/GuitarJam) by Julian-br, test take 101 | Fender Stratocaster into a Focusrite Scarlett Solo | [101.wav](https://huggingface.co/datasets/Julian-br/GuitarJam/blob/2d467bfec90af19301b01123494f4b2ba64c5a3a/guitar_jam/test/101.wav) |
| Low riff | [GuitarJam](https://huggingface.co/datasets/Julian-br/GuitarJam) by Julian-br, test take 415 | Fender Stratocaster into a Focusrite Scarlett Solo | [415.wav](https://huggingface.co/datasets/Julian-br/GuitarJam/blob/2d467bfec90af19301b01123494f4b2ba64c5a3a/guitar_jam/test/415.wav) |
| Bass | [115BPM Bass Loop 1](https://freesound.org/people/Sadiquecat/sounds/734950/) by Sadiquecat | Electric bass into a Zoom H5 | [bass.mp3](https://cdn.freesound.org/previews/734/734950_5287430-hq.mp3) |

The two Freesound inputs are their public high-quality MP3 previews. The two GuitarJam inputs are the original 44.1 kHz PCM files. The low riff is an improvised guitar phrase in a lower register.

### Rebuild the previews

Build the CLI from [RiffLumen 0.3.1](https://github.com/powerfooI/RiffLumen/tree/312b0d80be02d8a8f149e0efa0b2153c0e3d100a) using `cargo build --release --locked --bin rifflumen`. Save the four inputs in a separate directory using the names above. With Python 3 and FFmpeg including libmp3lame installed, run this command from the homepage checkout.

```sh
python3 tools/previews.py /path/to/target/release/rifflumen /path/to/inputs audio
```

The script sets one input trim per performance, applies short edge fades, converts to 48 kHz mono and sends the same input to every preset. Dry bypasses the rack. Wet uses the CLI's stereo output with 6 dB of master headroom. Each set has one playback length that includes time for effect tails. Keep the corresponding `data-seconds` values in `index.html` in sync with the renderer.

Each file receives a constant gain targeting −21 LUFS with a −2 dBTP ceiling before MP3 encoding at 192 kbps. The script checks decoded lengths and calculates waveform levels every 25 milliseconds from the encoded files. The page fetches waveform data once and streams only the selected clip.

## Visual assets

The logo comes from the [application repository](https://github.com/powerfooI/RiffLumen/tree/7947a6b40845791ac7125344f79f42db3af06770). The Packs screenshots show [RiffLumen 0.4.0](https://github.com/powerfooI/RiffLumen/tree/v0.4.0) running offline with the optional pack installed. The other bilingual screenshots show [desktop revision 3acc5db](https://github.com/powerfooI/RiffLumen/tree/3acc5db6e58714ce060d8ac53b808e2144e3c38c) rendered offline with test signals. The Tone Match example uses a known EQ and level change on the same source recording. The cover photograph is an AI-generated illustration.
