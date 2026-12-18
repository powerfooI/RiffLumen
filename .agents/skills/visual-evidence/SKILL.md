---
name: visual-evidence
description: Capture and show the finished RiffLumen terminal UI after user-visible changes, even without a PR. Use for requested screenshots, before/after comparisons, scripted interaction videos and PR evidence.
---

# RiffLumen visual evidence

Adapted from Roamgate's `visual-evidence` skill and
[ghdiff's pr-visual-evidence](https://github.com/GalvinGao/ghdiff/tree/main/.agents/skills/pr-visual-evidence).
See [the source license](LICENSE).

## Choose the evidence

Read the diff and identify the visible behavior to demonstrate. After implementing
and verifying a visible change, capture the current checkout and show the result
in the final reply. Skip screenshots for changes with no visible effect, such as
DSP internals, CI, documentation or tooling.

| Change | Useful evidence |
| --- | --- |
| Board, meters, dial or theme | A focused view of the affected control in context. Include both layouts when resizing matters. |
| Chain editing, routing or drag and drop | Show the relevant lanes, selection, parameters and destination. Capture motion when the interaction itself is requested. |
| Localization, navigation or a dialog | Show the affected language and state. Check narrow layouts for clipping and broken hit targets. |
| Device, tuner, recording or DAW behavior | Use the relevant real device or host for claims about it. A stopped board only demonstrates layout. |

Follow [CAPTURE.md](CAPTURE.md) to capture the real Rust executable in a
disposable terminal with an isolated library. Match dimensions, language, theme,
preset and data across comparisons. Compose a before/after comparison as one
labeled image. Keep the revision, working tree state, scenario and environment
with the local evidence. Never invent readings, audio activity or device state.

For explicit requests to demonstrate motion or multi-step interactions, include
a video unless the user asks for stills only. Script the interaction in one run
at normal speed. Leave exactly one second idle before the first action and after
the final visible result settles. Follow [VIDEO.md](VIDEO.md) for trimming and
verification.

## Show the result

Inspect the screenshot at full size. Check the frame for private device names,
paths, presets and recordings. Recapture with safe data if necessary. Embed a
finished screenshot in the final reply using an absolute local path, such as
`![RiffLumen dual signal chain](/absolute/path/to/chain.png)`. Identify the state
shown, link any video, and keep those files available outside the repository.

Run the relevant [local checks](../../../CONTRIBUTING.md#local-checks). Report
what was verified and any missing hardware or host coverage. If capture fails,
report the specific blocker and the checks that did run.

## Attach to a PR

Publish evidence only when requested. Check `gh pr create --help` or
`gh pr edit --help` for `--attach` support. Read the target PR body first and
preserve its summary, verification, issue links and unrelated evidence. Put the
screenshot on line one, followed by any [video](VIDEO.md#attach) and a short
caption naming the scenario and relevant limitations.

For a new PR that the user requested, prepare the prose in the capture directory.
Reference the exact path passed to `--attach` as a Markdown image. HTML image
tags do not get rewritten.

```bash
printf '![RiffLumen dual chain](%s)\n\n' "$shot_dir/pr-shot.png" > "$shot_dir/pr-body.md"
cat "$shot_dir/pr-prose.md" >> "$shot_dir/pr-body.md"
gh pr create --base main --head "$head_branch" --title "$pr_title" \
  --body-file "$shot_dir/pr-body.md" --attach "$shot_dir/pr-shot.png"
```

For an existing PR, use the following helper from the checkout when there is no
leading image or the leading single-line image should be replaced. For an
unrelated image or multi-line markup, edit a copy of the full body instead.

```bash
"$scripts/pr-attach-image.sh" --pr "$pr_number" --image "$shot_dir/pr-shot.png" \
  --alt "RiffLumen dual signal chain"
```

Fetch the resulting body, confirm that GitHub attachment URLs replaced the
local paths, open the media and verify the remaining prose. A failed upload can
still create or edit a PR. Inspect it before retrying. Link the verified PR
in the handoff. Keep raw recordings, scenarios and PR drafts out of Git.
