# RiffLumen for macOS

The GPUI desktop client uses the same Rust audio engine, session and preset library as the terminal app. Monitoring starts off. Desktop audio currently runs at 48 kHz with a 128-frame buffer. The terminal build remains available for hardware MIDI input, external model and IR import, backing tracks, recording and looping.

## Launch

From the repository root on macOS, build the local app with the Rust toolchain specified in the repository and Xcode Command Line Tools.

```sh
python3 desktop/bundle.py
open desktop/target/bundles/RiffLumen.app
```

The script signs the app locally and verifies the signature. It leaves installation and notarization to the developer. Allow microphone access when macOS asks to open your audio interface.

To try a separate library without changing your usual session, launch the same app with a temporary home.

```sh
open -n desktop/target/bundles/RiffLumen.app --args --home "$(mktemp -d)" --lang en --factory 5
```

Use `--lang zh` for Simplified Chinese. Factory numbers run from 1 to 10. A fresh library opens on STRIKE. On subsequent launches the app restores the last session. Both clients use the same library by default. Close one before switching to the other so the next client can save the session.

## Play and tune

1. Click **IN** and choose the input carrying your instrument. Click **OUT** and choose the channel pair connected to your headphones or speakers. Lower the listening level before enabling monitoring.
2. Press **Space** to start. Check the IN meter while playing a single string.
3. Press **T** to open the chromatic tuner. Mute the other strings and let one note ring. The tuner measures the dry input against A4 at 440 Hz. Negative cents mean flat and positive cents mean sharp. The center turns green within ±3 cents.
4. Press **M** to silence the app output while tuning. Direct monitoring on an audio interface can still be audible. Press **T** to return to the selected effect. Mute stays in its previous state.

## Edit a sound

Click a preset in **Factory**, **Saved** or **Stars**. Use the star beside the title to change favorites. Path A and path B run in parallel when B contains effects. Adjust their blend above the chain. POST processes the merged result.

Click **+** to open the effect bank. Click a choice to append it, or drag it onto a slot to insert it. Drag existing effects between paths. Drop on **+** to place one at the end. If a row extends beyond the window, scroll it horizontally.

Right-click an effect or use **•••** in the inspector. **Duplicate** inserts the copy immediately after the selected effect and clears its controller assignments. **Replace** keeps the slot and bypass state and loads the new effect with its default settings. Drop on a highlighted gap to insert between effects. Click a pedal's light to toggle it.

Drag a knob vertically or scroll over it for small changes. Each drag takes one undo step. Double-click a knob to restore its default. **Reset** restores the selected effect's parameters. Click the number below a knob to enter an integer within the displayed range. Type **OFF** to disable a filter where offered. Select a cabinet, mic or mode from its menu. Binary parameters use switches.

## Save a preset

**Save copy** creates a numbered preset. For example, saving STRIKE 01 creates STRIKE 02 if that number is free. The arrow beside **Save copy** opens three commands.

- **Save as** saves your current settings under a new name. Choose an unused name with letters, numbers, spaces, underscores or hyphens.
- **Rename** changes a local preset's name and keeps its favorites and unsaved edits. Use **Overwrite** separately to write the edits.
- **Overwrite** asks for confirmation before replacing a modified local preset. If the original has changed on disk or disappeared, save a new copy.

Factory presets support **Save copy** and **Save as**. Press Return to confirm an entry or Esc to cancel. The preset's source is stored with the session so that two sounds with the same title can have different favorites.

## Shortcuts

| Shortcut | Action |
| --- | --- |
| Space | Start or stop monitoring |
| T | Toggle the tuner |
| M / B | Toggle mute / bypass |
| − / + | Adjust monitor gain by 1 dB |
| Return / Delete | Toggle / remove the selected effect |
| ⌘Z / ⇧⌘Z | Undo / redo |
| ⌘D | Duplicate the selected effect |
| ⌘S | Save a new numbered copy |
| ⇧⌘S | Save under a new name |
| Esc | Dismiss a menu or dialog, close the effect bank or return from the tuner |
| F6 | Switch between English and Simplified Chinese |

## Component gallery

The [rifflumen-ui library](crates/rifflumen-ui/README.md) includes an interactive gallery with local demo values. It runs independently of the audio engine.

```sh
python3 desktop/bundle.py --gallery
open "desktop/target/bundles/RiffLumen UI.app"
```

## Development

The desktop client has its own Cargo workspace and lockfile to keep GPUI out of the terminal and plugin builds. Run these checks from the repository root.

```sh
cargo fmt --all --manifest-path desktop/Cargo.toml --check
cargo clippy --workspace --locked --manifest-path desktop/Cargo.toml --all-targets -- -D warnings
cargo test --workspace --locked --manifest-path desktop/Cargo.toml
```

For the shared engine tests, see [local checks](../CONTRIBUTING.md#local-checks).
