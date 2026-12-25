# RiffLumen homepage

[Live site](https://powerfooi.github.io/RiffLumen/) · [App source and guides](https://github.com/powerfooI/RiffLumen/tree/main)

GitHub Pages serves the root of the `gh-pages` branch. No build step or dependencies are required. Use a static HTTP server to preview changes, for example `python3 -m http.server 8000` from this directory. Use relative paths so that assets work under the project URL.

Use `?lang=en` or `?lang=zh` to share a specific language. Otherwise the page uses the visitor’s saved choice, then the browser’s primary language. Chinese locales use Simplified Chinese and all other locales use English. The switch also updates the desktop guide, screenshots and preset descriptions.

Open the preset picker to compare the ten factory sounds. Use the arrow keys or type a name to highlight a preset, Enter or Space to apply it and Escape to cancel. Playback keeps its position when the sound changes.

## Assets

- The logo and bilingual desktop screenshots come from the [application repository](https://github.com/powerfooI/RiffLumen/tree/7947a6b40845791ac7125344f79f42db3af06770). The cover photograph is an AI-generated illustration.
- The nine-second clips use [RiffLumen Lab](https://github.com/powerfooI/RiffLumen/blob/main/docs/lab.md) at the same revision. They contain synthetic test inputs, with no personal recordings, third-party models or backing tracks.
- Run `target/release/rifflumen-lab suite builtin /path/to/renders --audio` in the application checkout. To refresh the samples, run `python3 tools/previews.py /path/to/renders audio` here with FFmpeg installed. The script mixes the plucks, palm mute, bass and strum tests at two-second intervals, preserving overlapping tails, then sets a common listening level and computes waveform data from the MP3s.

See [LICENSE](LICENSE).
