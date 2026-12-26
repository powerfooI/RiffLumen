# rifflumen-ui

Reusable macOS GPUI controls for audio applications. GPUI is the only direct dependency. The host owns parameter values, preset data, audio I/O and translation. The widgets accept labels, values and event handlers.

## Run the gallery

From the repository root, run the gallery in English or add `-- --zh` for Simplified Chinese.

```sh
cargo run --locked --manifest-path desktop/Cargo.toml -p rifflumen-ui --example gallery
```

To build a locally signed, standalone app, use `python3 desktop/bundle.py --gallery`. Open `desktop/target/bundles/RiffLumen UI.app`. This target has no microphone permission string and opens no audio streams. Its waveform, meter levels and pitch values are generated demonstration data.

- Select a pedal and drag a dial. Switch the pedal off to check disabled controls. Click a light to toggle one pedal independently.
- Click a dial readout to enter a percentage. Right-click a pedal and choose **Reset effect** to preview a notification.
- Move a fader to change the corresponding level meter. Double-click any value control to restore its default.
- Drag the playhead or tune the displayed A2 across the center band. Switch off the pitch display to see the idle state.
- Try the four accents in the top menu. F6 changes language. Escape dismisses the menu or reset dialog.

## Add a control

Use an ID that stays stable across renders and is unique among siblings. Supply the current model value on each render. The change handler receives an absolute integer in the declared range. Notify the view after updating the model.

```rust
use gpui::{Context, IntoElement, Render, Window};
use rifflumen_ui::{knob, theme::GOLD};

struct Gain {
    value: i16,
}

impl Render for Gain {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        knob("gain")
            .label("Gain")
            .range(0..=100)
            .step(1)
            .value(self.value)
            .display(format!("{} %", self.value))
            .default_value(50)
            .accent(GOLD)
            .on_change(cx.listener(|view, &value, _, cx| {
                view.value = value;
                cx.notify();
            }))
    }
}
```

`slider` and `fader` accept the same options. Give a fader a container with a defined height. A disabled control or a control without a change handler ignores pointer input. Scroll a control vertically to step its value. Horizontal scrolling remains available to the enclosing row.

Use `on_gesture` to begin and end a drag transaction. Apply each `on_change` value as it arrives. An `on_edit` callback makes the numeric readout clickable without starting a drag. Set `hint` to display a tooltip over the label.

Keep one `TextInput` entity for the lifetime of a prompt. Create it when opening the prompt, read `value()` on submission, and defer Return and Escape handling while `composing()` is true. Restore the previous focus handle on dismissal.

## Buttons and icons

Pass a plain caption, an `Icon`, or a caption with a leading or trailing icon to `button`. Use `Icon::Play.before("Play")` or `Icon::Right.after("Next")` to keep the drawing centered as the caption changes language. Both parts share the disabled color and click target. An icon alone gets a 32 pt square. Use `.size(px(26.))` for compact rows. For custom layouts, `Icon::Plus.draw(tint)` supplies the same 14 pt canvas.

## Composition

| Area | API | Owner responsibility |
| --- | --- | --- |
| Theme and layout | `theme`, `row`, `col`, `label`, `strong`, `mono` | Choose the layout and text |
| Commands | `button`, `Icon`, `ButtonLabel`, `switch`, `dropdown`, `MenuEvent` | Store selection and expanded state |
| Input and dialogs | `TextInput`, `Prompt::panel`, `dialog`, `dialog_panel` | Supply localized labels, validate input and restore focus |
| Menus and feedback | `context_menu`, `menu_item`, `tooltip`, `toast` | Position the menu, handle dismissal and set the notification lifetime |
| Effects | `Pedal::tile`, `pedal_icon`, `PedalShape` | Map the effect type and attach selection and drag handlers |
| Meters | `level_meter` | Pass linear amplitude and limiter state |
| Tuning | `Pitch`, `Tuning`, `tuner`, `tuning_scale` | Supply pitch and localized status text. Use `tuner` for a compact row or `tuning_scale` for the full editor. |
| Curve editor | `Curve`, `Handle`, `CurveEvent` | Supply normalized samples and handles, map drag coordinates from the bottom left and group edits between Begin and End |
| Waveform | `waveform` | Provide an array of peak bins and a normalized playhead position |

Keep device polling and audio processing in the host. Prepare waveform peaks outside the render loop. Use a separate GPUI entity for frequently changing readouts so that updating a meter does not require rebuilding a whole pedalboard.
