# Scripted video evidence

Use [CAPTURE.md](CAPTURE.md) to prepare the checkout, capture workspace and
dependencies. Finishing requires Python 3 and FFmpeg with libx264.

## Record

Use a single scenario module. Set up the initial view in `setup` and put the
relevant actions and assertions in `run`. Keep the original speed and include
the complete transition, including any loading behavior being demonstrated.
Give the viewer enough time to read successive steps. Avoid waits between
separate agent calls by recording the entire scenario in one process.

```bash
cat > "$capture_work/scenario.mjs" <<'JS'
export const flags = ["--lang", "en", "--factory", "10"];
export async function setup(page, { waitFor }) {
  await waitFor("F6 EN");
}
export async function run(page, { waitFor }) {
  await page.keyboard.press("x");
  await waitFor("EFFECT BANK");
  await page.waitForTimeout(650);
  await page.keyboard.press("F6");
  await waitFor("FX  /"); // The Chinese effect bank heading.
}
JS
shot_dir=$(cd "$capture_work" && node "$scripts/record-interaction.mjs" \
  "$repo_root" scenario.mjs --video)
raw_video="$shot_dir/raw.webm"
```

The run also produces `pr-shot.png` of the final state. Send scenario logs
to stderr so stdout contains only the run directory. Setup and recording
margins are part of the raw video. Retain the scenario and metadata locally.
For drag gestures where the pointer itself matters, verify that it appears
in the recording or use native window recording with cursor capture.

## Finish with exact idle boundaries

Normalize to 30 fps and inspect the frames around the first action and the
final settled result.

```bash
ffmpeg -n -i "$raw_video" -vf fps=30 "$shot_dir/frame-%06d.png"
```

PNG `frame-000001.png` is zero-based index 0 for the helper. Choose
`start_frame` as the last still frame before the first relevant action.
Choose `end_frame` as the first fully settled frame after the final action.
Include relevant pointer movement and the entire transition tail. Inspect the
actual frames for each recording to set these two variables.

```bash
python3 "$scripts/finish-video.py" "$raw_video" "$shot_dir/evidence.mp4" \
  --start-frame "$start_frame" --end-frame "$end_frame"
ffprobe -v error -select_streams v:0 -show_entries stream=r_frame_rate,nb_frames \
  "$shot_dir/evidence.mp4"
```

The helper keeps both boundary frames and adds 29 copies at each end for
exactly one second of idle time on each side. The silent H.264 MP4 should
contain `end_frame - start_frame + 1 + 58` frames at 30 fps. Review playback
and check the boundary frames. Ensure all actions are readable, no private
content appears and there is no unrelated setup or teardown.

## Attach

When publication is requested, preserve the screenshot on line one and place
the video below it in its own paragraph. Add a short caption and preserve
the original PR prose. Use the same absolute file path in the body and
`--attach`. GitHub CLI rewrites the standalone Markdown image reference
`![Interaction video](/absolute/path/to/evidence.mp4)` to a playable video URL.

```bash
gh pr view "$pr_number" --json body --jq .body > "$shot_dir/pr-body.md"
# Insert the video reference and caption in the downloaded body before editing.
gh pr edit "$pr_number" --body-file "$shot_dir/pr-body.md" \
  --attach "$shot_dir/evidence.mp4"
```

For a new PR, include both references and both `--attach` flags in the same
creation command. The image helper only manages the leading screenshot.
Inspect the updated body and open the uploaded video to verify playback. If
attachment support is missing, supply the local MP4 and report the gap. Check
the PR for partial success before retrying an upload.
