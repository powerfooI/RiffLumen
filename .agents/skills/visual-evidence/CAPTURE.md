# Capturing RiffLumen

The helper builds the selected checkout with Cargo, launches its release binary
in a real pseudo-terminal and displays the output in xterm.js in headless
Chromium. Playwright drives the terminal and captures only its cell grid.
The helper starts no web server. For native terminal rendering bugs or DAW
parameter views, also verify in the affected terminal or host and capture that
window when available.

## Prepare an isolated workspace

Run from the RiffLumen checkout on macOS. Use a temporary directory for Node
dependencies and artifacts. Keep the shell variables for later steps.

```bash
repo_root=$(git rev-parse --show-toplevel)
scripts="$repo_root/.agents/skills/visual-evidence/scripts"
capture_work=$(mktemp -d /tmp/rifflumen-visual.XXXXXXXX)
(
  cd "$capture_work" || exit 1
  printf '{"private":true}\n' > package.json
  npm install --no-audit --no-fund --no-save playwright@1.63.0 @xterm/xterm@6.0.0 node-pty@1.1.0
  helper="node_modules/node-pty/prebuilds/darwin-$(node -p process.arch)/spawn-helper"
  if [ -f "$helper" ] && [ ! -x "$helper" ]; then chmod u+x "$helper"; fi
  ./node_modules/.bin/playwright install chromium
)
```

Use an existing compatible capture environment if available. The executable
permission above handles macOS prebuilds unpacked without the helper's execute
bit. Neither npm dependencies nor browser binaries belong in the Rust project.

## Capture the board

```bash
shot_dir=$(cd "$capture_work" && node "$scripts/record-interaction.mjs" "$repo_root")
printf '%s\n' "$shot_dir/pr-shot.png"
```

Each run prints its own directory and saves `pr-shot.png` and `capture.json`
with the Git revision, local change summary, grid size, launch flags and browser
version. The default is 110 × 34 columns and rows. The child receives a temporary
home and `--home` library. The operating system can still report real device
names. Inspect these and any paths before sharing a capture.

Monitoring starts off. Keep it off for layout work. Use controlled test
routing and low playback levels for authorized live tests. Use disposable data
for save, library and recording scenarios. Do not capture a personal library,
enable monitoring, or change system routing just to populate a meter.

## Exercise a specific state

Write a small module inside the capture workspace. This example opens DUAL
and waits for the effect bank to appear.

```bash
cat > "$capture_work/chain.mjs" <<'JS'
export const flags = ["--factory", "10", "--lang", "en"];
export const cols = 110, rows = 34;
export async function run(page, { waitFor }) {
  await page.keyboard.press("x");
  await waitFor("EFFECT BANK");
}
JS
shot_dir=$(cd "$capture_work" && node "$scripts/record-interaction.mjs" "$repo_root" chain.mjs)
```

Optional `setup(page, { waitFor, outputDir })` and `run` functions receive the
same Playwright page, a text assertion against the terminal buffer and the run
directory. Use real key presses and mouse events. Wait for a distinct visible
result before capturing. Read the live screen with `window.term.buffer.active`
when a text assertion alone cannot distinguish the states. Do not inject UI
text into the terminal. For pointer input, divide the measured width and height
of `.xterm-screen` by the grid dimensions and target cell centers.

For the compact view, try 40 × 13 and use a marker visible at that size.
For example, check the English chain title with `waitFor("CHAIN")`. Use
`--lang zh` to check Chinese text. Match the scenario to the behavior being
tested. Inspect the result for clipping, missing glyphs and temporary states.

For high-resolution stills, add `export const scale = 2;` to the scenario.
This doubles the pixel density while preserving the terminal grid. Video
recordings stay at 1×. For README work, copy only the selected PNGs into
`docs/screenshots/`. Keep the scenarios, test tracks and review captures
in the scratch directory.

## Before and after

Use the PR's actual base revision or the task's starting revision. Create a
disposable detached worktree for the baseline and leave the user's checkout
intact. Run the same helper with the baseline directory in place of `"$repo_root"`.
The baseline need not contain the skill. Use flags supported by each revision.
Capture the same state at the same dimensions, then combine the two actual
images into a single labeled comparison. Keep both originals and record the
two revision IDs. If the baseline cannot be reproduced, label the result
as after-only.

Keep shareable outputs in a durable directory outside the repository, such as
the current Codex task's output directory. Remove only scratch files and
worktrees created for this run once they are no longer needed.
