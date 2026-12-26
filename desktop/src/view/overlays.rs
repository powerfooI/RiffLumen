//! Transient desktop UI. The rig rechecks editable targets on submission.
use super::*;
use crate::rig::{Cue, InstrumentEdit, Rig};
use gpui::{Entity, KeyDownEvent, Pixels, Point, Task, Timer};
use std::time::Duration;

mod more;
pub(super) use more::More;

#[derive(Clone, Copy)]
enum Menu {
    More(More),
    Save,
    Effect(Slot, Point<Pixels>),
}

impl Menu {
    // Let the normal bindings handle only shortcuts advertised by this menu.
    fn accepts(self, k: &gpui::Keystroke, rig: &Rig) -> bool {
        let m = k.modifiers;
        if m.alt || m.control {
            return false;
        }
        match self {
            Self::More(group) => !m.platform && !m.shift && group.accepts(k.key.as_str(), rig),
            Self::Save => {
                m.platform && matches!((k.key.as_str(), m.shift), ("s", true) | ("p", false))
            }
            Self::Effect(slot, _) => {
                !m.shift
                    && rig.page == Page::Parameters
                    && rig.selected == Some(slot)
                    && match (k.key.as_str(), m.platform) {
                        ("enter" | "backspace" | "delete", false) => true,
                        ("d", true) => slot.check_insert(rig.session.board()).is_ok(),
                        _ => false,
                    }
            }
        }
    }
}

#[derive(Clone, Copy)]
pub(crate) enum Form {
    TakeName,
    TakeNote,
    ProjectName,
    RenameProject(usize),
    CopyProject(usize),
    DeleteProject(usize),
    ModelTags,
    Instrument(InstrumentEdit),
    SaveAs,
    Rename,
    Overwrite,
    Value(usize),
    Tempo,
    ClearLoop,
    MidiCc(rifflumen::editor::Binding),
    Slot(usize),
    KeepSide,
    StoreScene(usize),
    ClearScene(usize),
    RemoveSong(usize),
    Route(rifflumen::editor::RouteControl),
}

struct Prompt {
    form: Form,
    title: String,
    hint: String,
    input: Option<Entity<ui::TextInput>>,
    error: String,
}

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Choice {
    Library,
    Parameter(usize),
    MidiPort,
    MidiPedal,
}

#[derive(Default)]
pub(crate) struct Overlays {
    menu: Option<Menu>,
    pub(super) choice: Option<Choice>,
    prompt: Option<Prompt>,
    toast: Option<Task<()>>,
}
impl Overlays {
    pub(crate) fn block_midi(&self) -> bool {
        self.prompt.is_some() || self.choice.is_some() || self.menu.is_some()
    }
    pub(crate) fn close_menus(&mut self) {
        self.choice = None;
        self.menu = None;
    }
}

impl Studio {
    pub(crate) fn show_feedback(&mut self, error: bool, cx: &mut Context<Self>) {
        self.overlays.toast = (!error && !self.rig.message.is_empty()).then(|| {
            cx.spawn(async move |this, cx| {
                Timer::after(Duration::from_secs(3)).await;
                let _ = this.update(cx, |s, cx| {
                    s.rig.message.clear();
                    cx.notify()
                });
            })
        });
    }
    pub(crate) fn overlay_keys(
        &mut self,
        e: &KeyDownEvent,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let key = e.keystroke.key.as_str();
        if let Some(p) = &self.overlays.prompt {
            if !p
                .input
                .as_ref()
                .is_some_and(|input| input.read(cx).composing())
            {
                match key {
                    "escape" => self.dismiss_prompt(w, cx),
                    "enter" if !e.is_held => self.submit(w, cx),
                    _ => {}
                }
            }
            return true;
        }
        if self.overlays.menu.is_some() || self.overlays.choice.is_some() {
            if key == "escape" {
                self.overlays.close_menus();
                cx.notify();
            } else if !e.is_held
                && self
                    .overlays
                    .menu
                    .is_some_and(|m| m.accepts(&e.keystroke, &self.rig))
            {
                self.overlays.close_menus();
                cx.notify();
                return false;
            }
            return true;
        }
        false
    }
    pub(super) fn show_hints(&self) -> bool {
        self.overlays.menu.is_none()
            && self.overlays.choice.is_none()
            && self.overlays.prompt.is_none()
            && self.device_picker.is_none()
            && !self.rig.needs_recovery()
    }
    pub(super) fn save_controls(&self, cx: &mut Context<Self>) -> Div {
        let r = &self.rig;
        let expanded = matches!(self.overlays.menu, Some(Menu::Save));
        row()
            .relative()
            .gap(px(2.))
            .child(
                action_button(
                    "save",
                    r.text("Save copy", "保存副本"),
                    GOLD,
                    Action::Save,
                    r.can_save(),
                    cx,
                )
                .bg(rgb(WARM))
                .when(self.show_hints(), |s| {
                    s.tooltip(ui::shortcut_tooltip(
                        r.text("Save a numbered copy", "保存编号副本"),
                        "⌘S",
                    ))
                }),
            )
            .child(
                ui::button(
                    ("save-menu", usize::from(expanded)),
                    Icon::vertical(expanded),
                    GOLD,
                    r.can_save(),
                    cx.listener(move |s, _, _, cx| {
                        s.overlays.menu = (!expanded).then_some(Menu::Save);
                        cx.notify();
                    }),
                )
                .bg(rgb(WARM))
                .when(self.show_hints(), |s| {
                    s.tooltip(ui::tooltip(r.text("More save options", "更多保存选项")))
                }),
            )
            .when(expanded, |s| {
                s.child(
                    div()
                        .absolute()
                        .right_0()
                        .top(px(BUTTON_HEIGHT + 4.))
                        .child(self.popup(Menu::Save, cx)),
                )
            })
    }
    pub(super) fn effect_menu(
        &mut self,
        slot: Slot,
        position: Point<Pixels>,
        cx: &mut Context<Self>,
    ) {
        self.apply(Action::Select(slot), cx);
        self.overlays.menu = Some(Menu::Effect(slot, position));
    }
    fn popup(&self, menu: Menu, cx: &mut Context<Self>) -> gpui::AnyElement {
        let anchor = match menu {
            Menu::Effect(_, point) => gpui::anchored().position(point),
            Menu::More(group) if group.opens_above() => {
                gpui::anchored().anchor(gpui::Corner::BottomRight)
            }
            _ => gpui::anchored().anchor(gpui::Corner::TopRight),
        };
        ui::anchored_menu(
            anchor,
            self.menu_items(menu, cx),
            cx.listener(|s, _, _, cx| {
                s.overlays.menu = None;
                cx.notify()
            }),
        )
        .into_any_element()
    }
    fn menu_items(&self, menu: Menu, cx: &mut Context<Self>) -> Div {
        let r = &self.rig;
        let mut items = col();
        match menu {
            Menu::More(group) => return self.more_items(group, cx),
            Menu::Save => {
                let local = matches!(r.entry(), Some(Entry::File(_)));
                for (i, (title, hint, form, enabled)) in [
                    (r.text("Save as…", "另存为…"), "⇧⌘S", Form::SaveAs, true),
                    (r.text("Rename…", "重命名…"), "", Form::Rename, local),
                    (
                        r.text("Overwrite…", "覆盖保存…"),
                        "",
                        Form::Overwrite,
                        local && r.session.dirty(),
                    ),
                ]
                .into_iter()
                .enumerate()
                {
                    items = items.child(ui::menu_item(
                        ("save-option", i),
                        title,
                        hint,
                        enabled,
                        false,
                        cx.listener(move |s, _, w, cx| s.open_prompt(form, w, cx)),
                    ));
                }
                items = items.child(ui::menu_item(
                    "programs",
                    r.text("Plugin slots…", "插件槽位…"),
                    "⌘P",
                    true,
                    false,
                    cx.listener(|s, _, _, cx| s.apply(Action::Slots, cx)),
                ));
            }
            Menu::Effect(slot, _) => {
                let Some(fx) = slot.pedal(r.session.board()) else {
                    return items;
                };
                let toggle = if fx.enabled {
                    r.text("Bypass", "旁通")
                } else {
                    r.text("Enable", "启用")
                };
                for (i, (title, hint, action)) in [
                    (toggle, "Enter", Action::Toggle(slot)),
                    (
                        r.text("Duplicate", "复制到后方"),
                        "⌘D",
                        Action::Duplicate(slot),
                    ),
                    (
                        r.text("Replace…", "替换…"),
                        "",
                        Action::PickReplacement(slot),
                    ),
                    (r.text("Reset", "重置"), "", Action::Reset),
                    (r.text("Remove", "移除"), "Delete", Action::Remove),
                ]
                .into_iter()
                .enumerate()
                {
                    let enabled = !matches!(action, Action::Duplicate(_))
                        || slot.check_insert(r.session.board()).is_ok();
                    items = items.child(ui::menu_item(
                        ("effect-option", i),
                        title,
                        hint,
                        enabled,
                        matches!(action, Action::Remove),
                        cx.listener(move |s, _, _, cx| s.apply(action, cx)),
                    ));
                }
            }
        }
        items
    }
    pub(crate) fn open_prompt(&mut self, form: Form, w: &mut Window, cx: &mut Context<Self>) {
        let r = &self.rig;
        if r.needs_recovery() || self.device_picker.is_some() || r.loading() || r.audition.is_some()
        {
            return;
        }
        if matches!(form, Form::SaveAs | Form::Rename | Form::Overwrite) && !r.can_save() {
            self.rig.message = r
                .text(
                    "Apply or cancel the routing changes first.",
                    "请先应用或取消路由修改。",
                )
                .into();
            self.show_feedback(false, cx);
            cx.notify();
            return;
        }
        let board = r.session.board();
        let (title, hint, initial) = match form {
            Form::TakeNote => (
                r.text("Version note", "版本备注").into(),
                r.text(
                    "Up to 160 characters. Clear the text to remove the note.",
                    "最多 160 个字符，清空文字即可删除备注。",
                )
                .into(),
                Some(
                    r.hub
                        .selected_take()
                        .map(|t| t.note.clone())
                        .unwrap_or_default(),
                ),
            ),
            Form::TakeName => (
                r.text("Rename recording", "重命名录音").into(),
                r.text(
                    "Display name only. Both WAV files keep their original names.",
                    "只修改显示名称，保留两个 WAV 文件的原名。",
                )
                .into(),
                Some(r.hub.title(r.hub.selected.as_ref().unwrap())),
            ),
            Form::RenameProject(i) => (
                r.text("Rename project", "重命名存档").into(),
                r.text(
                    "Linked recordings follow the new name.",
                    "已有录音会继续关联到此存档。",
                )
                .into(),
                Some(r.hub.prefs.projects[i].name.clone()),
            ),
            Form::CopyProject(_) => (
                r.text("Duplicate project", "复制存档").into(),
                r.text(
                    "Copy settings and reuse the backing file. Takes stay with the original.",
                    "复制存档设置并共用伴奏文件，已有录音仍关联原存档。",
                )
                .into(),
                Some(String::new()),
            ),
            Form::DeleteProject(i) => (
                r.text("Delete project?", "删除存档？").into(),
                format!(
                    "{}  /  {}",
                    r.hub.prefs.projects[i].name,
                    r.text(
                        "All audio files will be kept.",
                        "将保留所有录音和伴奏文件。"
                    )
                ),
                None,
            ),
            Form::ProjectName => (
                r.text("New practice project", "新建练习存档").into(),
                r.text(
                    "Save the current backing track, tone, tempo and loop.",
                    "保存当前伴奏、音色、速度和循环区间。",
                )
                .into(),
                Some(String::new()),
            ),
            Form::ModelTags => (
                r.text("Model tags", "模型标签").into(),
                r.text(
                    "Up to 96 characters. Clear to remove.",
                    "最多 96 个字符，留空即可清除。",
                )
                .into(),
                Some(r.tags().into()),
            ),
            Form::Instrument(edit) => {
                let Some(fields) = r.instrument_prompt(edit) else {
                    return;
                };
                fields
            }
            Form::SaveAs => (
                r.text("Save preset as", "另存为新预设").into(),
                r.text("Choose a new name for this sound.", "输入新的音色名称。")
                    .into(),
                Some(board.name.clone()),
            ),
            Form::Rename => (
                r.text("Rename preset", "重命名预设").into(),
                r.text(
                    "Unsaved edits will stay unsaved.",
                    "重命名会保留当前编辑，修改仍需单独保存。",
                )
                .into(),
                Some(board.name.clone()),
            ),
            Form::Overwrite => {
                let Some(Entry::File(path)) = r.entry() else {
                    return;
                };
                let filename = path.file_name().unwrap_or_default().to_string_lossy();
                (
                    r.text("Overwrite saved preset?", "覆盖原有预设？").into(),
                    format!(
                        "{}  {}",
                        r.text("Replace the saved settings in", "将当前设置写入"),
                        filename
                    ),
                    None,
                )
            }
            Form::Route(control) => {
                let Some(draft) = &r.draft else { return };
                let spec = control.spec(draft);
                (
                    r.text("Routing value", "路由参数").into(),
                    format!("{} – {} {}", spec.min, spec.max, spec.unit),
                    Some(control.value(draft).to_string()),
                )
            }
            Form::KeepSide => (
                if r.session.side_b() {
                    r.text("End comparison and keep B?", "结束对比并保留 B 音色？")
                } else {
                    r.text("End comparison and keep A?", "结束对比并保留 A 音色？")
                }
                .into(),
                r.text(
                    "The other side's unsaved changes and undo history will be lost.",
                    "另一侧未保存的修改和撤销记录将丢失。",
                )
                .into(),
                None,
            ),
            Form::StoreScene(i) => (
                format!("{} {}?", r.text("Replace scene", "覆盖场景"), i + 1),
                r.text(
                    "Store the current pedal settings and levels in this scene.",
                    "将当前效果参数与电平写入此场景。",
                )
                .into(),
                None,
            ),
            Form::ClearScene(i) => (
                format!("{} {}?", r.text("Clear scene", "清空场景"), i + 1),
                r.text(
                    "This also clears the scene’s MIDI assignment.",
                    "该场景的 MIDI 映射也会被清除。",
                )
                .into(),
                None,
            ),
            Form::RemoveSong(i) => (
                format!("{} {:02}?", r.text("Remove entry", "移除曲目"), i + 1),
                r.text(
                    "The original preset and the current sound will stay unchanged.",
                    "原预设和当前音色都会保留。",
                )
                .into(),
                None,
            ),
            Form::Slot(n) => (
                format!("{} U{n:02}?", r.text("Overwrite slot", "覆盖槽位")),
                format!(
                    "{}  {}",
                    r.text("Write the current tone", "写入当前音色"),
                    board.name
                ),
                None,
            ),
            Form::ClearLoop => (
                r.text("Clear the loop?", "清空循环？").into(),
                r.text(
                    "This erases the phrase and its overdub. Exported WAV files stay on disk.",
                    "将清除当前循环和叠录，已导出的 WAV 文件会保留。",
                )
                .into(),
                None,
            ),
            Form::MidiCc(target) => (
                r.text("Assign MIDI controller", "分配 MIDI 控制器").into(),
                r.text("CC number from 0 to 119", "CC 编号范围为 0 到 119")
                    .into(),
                Some(
                    target
                        .number(board)
                        .map(|v| v.to_string())
                        .unwrap_or_default(),
                ),
            ),
            Form::Tempo => (
                r.text("Tempo", "节拍速度").into(),
                "30 – 300 BPM".into(),
                Some(r.session.transport().mix().bpm.to_string()),
            ),
            Form::Value(i) => {
                let Some(fx) = r.selected.and_then(|s| s.pedal(board)) else {
                    return;
                };
                let Some(spec) = fx.kind.parameters().get(i) else {
                    return;
                };
                let off = fx.kind.off_value(i);
                let min = spec.min + i16::from(off == Some(spec.min));
                let max = spec.max - i16::from(off == Some(spec.max));
                let q = fx.kind == Kind::Peq && spec.unit == "×0.1";
                let hint = if q {
                    "0.2 – 10.0".into()
                } else {
                    format!(
                        "{min} – {max} {}{}",
                        spec.unit,
                        if off.is_some() { "   |   OFF" } else { "" }
                    )
                };
                let current = fx.values[i];
                (
                    format!("{}   /   {}", fx.kind.name(), spec.name),
                    hint,
                    Some(if q {
                        format!("{:.1}", f32::from(current) / 10.)
                    } else if off == Some(current) {
                        "OFF".into()
                    } else {
                        current.to_string()
                    }),
                )
            }
        };
        self.overlays.close_menus();
        let input = initial.map(|text| cx.new(|cx| ui::TextInput::new(text, w, cx)));
        self.overlays.prompt = Some(Prompt {
            form,
            title,
            hint,
            input,
            error: String::new(),
        });
        cx.notify();
    }
    fn dismiss_prompt(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.overlays.prompt = None;
        self.focus.focus(w);
        cx.notify();
    }
    fn submit(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let Some(p) = &mut self.overlays.prompt else {
            return;
        };
        let text = p
            .input
            .as_ref()
            .map(|input| input.read(cx).value())
            .unwrap_or_default();
        let result = match p.form {
            Form::TakeName => self.rig.rename_take(text),
            Form::TakeNote => self.rig.note_take(text),
            Form::ProjectName => self.rig.new_project(text),
            Form::RenameProject(i) => self.rig.rename_project(i, text),
            Form::CopyProject(i) => self.rig.copy_project(i, text),
            Form::DeleteProject(i) => self.rig.delete_project(i),
            Form::ModelTags => self.rig.tag_model(text),
            Form::Instrument(edit) => self.rig.edit_instrument(edit, text),
            Form::SaveAs => self.rig.save_named(text, false),
            Form::Rename => self.rig.save_named(text, true),
            Form::Route(c) => self.rig.exact_route(c, text),
            Form::KeepSide => self.rig.act(Action::Stage(Cue::Keep)),
            Form::StoreScene(i) => self.rig.act(Action::Stage(Cue::Store(i))),
            Form::ClearScene(i) => self.rig.act(Action::Stage(Cue::Clear(i))),
            Form::RemoveSong(i) => self.rig.act(Action::Stage(Cue::RemoveSong(i))),
            Form::Slot(n) => self.rig.write_slot(n, true),
            Form::Overwrite => self.rig.overwrite(),
            Form::ClearLoop => self.rig.act(Action::Loop(LoopCommand::Tape(
                rifflumen::practice::looper::Action::Clear,
            ))),
            Form::MidiCc(target) => self.rig.assign_cc(target, text),
            Form::Tempo => self.rig.set_tempo(text),
            Form::Value(i) => self.rig.set_exact(i, text),
        };
        if let Err(err) = result {
            p.error = self.rig.language.describe(err.as_ref());
            cx.notify();
            return;
        }
        self.dismiss_prompt(w, cx);
        self.follow_song();
        self.show_feedback(false, cx);
        self.sync(cx);
    }
    fn prompt_panel(&self, p: &Prompt, cx: &mut Context<Self>) -> Div {
        let r = &self.rig;
        let confirm = match p.form {
            Form::Instrument(InstrumentEdit::Bind(_)) => r.text("Link", "绑定"),
            Form::Instrument(InstrumentEdit::Unbind(_)) => r.text("Unlink", "解绑"),
            Form::Instrument(InstrumentEdit::CaptureChain(_)) => r.text("Save chain", "保存专属链"),
            Form::Instrument(InstrumentEdit::ClearChain(_)) => r.text("Delete", "删除"),
            Form::Instrument(InstrumentEdit::Save) => r.text("Save", "保存"),
            Form::Instrument(InstrumentEdit::Rename(_)) => r.text("Rename", "重命名"),
            Form::Instrument(InstrumentEdit::Update(_)) => r.text("Update", "更新"),
            Form::Instrument(InstrumentEdit::Remove(_)) => r.text("Delete", "删除"),
            Form::RenameProject(_)
            | Form::CopyProject(_)
            | Form::TakeName
            | Form::TakeNote
            | Form::ProjectName
            | Form::ModelTags
            | Form::SaveAs => r.text("Save", "保存"),
            Form::Rename => r.text("Rename", "重命名"),
            Form::KeepSide if r.session.side_b() => r.text("Keep B", "保留 B"),
            Form::KeepSide => r.text("Keep A", "保留 A"),
            Form::ClearScene(_) | Form::ClearLoop => r.text("Clear", "清空"),
            Form::DeleteProject(_) => r.text("Delete", "删除"),
            Form::RemoveSong(_) => r.text("Remove", "移除"),
            Form::StoreScene(_) | Form::Overwrite | Form::Slot(_) => {
                r.text("Overwrite", "覆盖保存")
            }
            Form::MidiCc(_) | Form::Tempo | Form::Route(_) | Form::Value(_) => {
                r.text("Apply", "应用")
            }
        };
        ui::Prompt {
            title: &p.title,
            hint: &p.hint,
            input: p.input.clone(),
            error: &p.error,
            cancel: r.text("Cancel", "取消"),
            confirm,
            destructive: matches!(
                p.form,
                Form::Overwrite
                    | Form::Instrument(
                        InstrumentEdit::Remove(_)
                            | InstrumentEdit::Update(_)
                            | InstrumentEdit::ClearChain(_)
                    )
                    | Form::Slot(_)
                    | Form::StoreScene(_)
                    | Form::ClearLoop
                    | Form::ClearScene(_)
                    | Form::DeleteProject(_)
                    | Form::RemoveSong(_)
                    | Form::KeepSide
            ),
        }
        .panel(
            cx.listener(|s, _, w, cx| s.dismiss_prompt(w, cx)),
            cx.listener(|s, _, w, cx| s.submit(w, cx)),
        )
    }
    // A bottom-right toast covers the last slot's write button in compact windows.
    pub(super) fn slot_notice(&self) -> Option<&str> {
        (self.rig.page == Page::Slots
            && self.overlays.toast.is_some()
            && !self.rig.message.is_empty())
        .then_some(self.rig.message.as_str())
    }

    pub(super) fn draw_overlays(&self, root: Div, cx: &mut Context<Self>) -> Div {
        if self.rig.needs_recovery() || self.device_picker.is_some() {
            return root;
        }
        if let Some(p) = &self.overlays.prompt {
            return root.child(self.prompt_panel(p, cx));
        }
        root.when(
            !self.rig.message.is_empty() && self.slot_notice().is_none(),
            |root| {
                root.child(ui::toast(
                    self.rig.message.clone(),
                    self.overlays.toast.is_none(),
                    cx.listener(|s, _, _, cx| {
                        s.rig.message.clear();
                        s.overlays.toast = None;
                        cx.notify()
                    }),
                ))
            },
        )
        .when_some(
            self.overlays
                .menu
                .filter(|menu| matches!(menu, Menu::Effect(..))),
            |root, menu| root.child(self.popup(menu, cx)),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rig::FORMAT;
    use rifflumen::{preset::factory, session::Session};

    #[test]
    fn regional_menus_respect_page_specific_bindings() {
        let home = tempfile::tempdir().unwrap();
        let mut rig = Rig::attach(
            Session::new(factory(4), FORMAT, 0, vec![], vec![]),
            home.path().to_owned(),
            None,
            false,
        );
        let accepts = |group, key, r: &Rig| {
            Menu::More(group).accepts(&gpui::Keystroke::parse(key).unwrap(), r)
        };
        for (group, keys) in [
            (More::Tools, &["j", "l"][..]),
            (More::Preset, &["a", "v", "d"]),
            (More::Sidebar, &["f1", "f5", "f6"]),
            (More::Audio, &["f9"][..]),
        ] {
            for key in keys {
                assert!(accepts(group, key, &rig), "{key}");
            }
            for key in ["space", "cmd-d", "shift-a", "ctrl-j"] {
                assert!(!accepts(group, key, &rig));
            }
        }
        rig.page = Page::Practice;
        assert!(!accepts(More::Preset, "a", &rig));
        assert!(accepts(More::Preset, "d", &rig));
        for page in [Page::Scenes, Page::Looper] {
            rig.page = page;
            assert!(!accepts(More::Preset, "d", &rig));
            assert!(accepts(More::Preset, "a", &rig));
        }
    }

    #[test]
    fn menus_only_forward_their_own_shortcuts_to_the_current_target() {
        let home = tempfile::tempdir().unwrap();
        let mut rig = Rig::attach(
            Session::new(factory(4), FORMAT, 0, vec![], vec![]),
            home.path().to_owned(),
            None,
            false,
        );
        let key = |name| gpui::Keystroke::parse(name).unwrap();
        let menu = Menu::Effect(rig.selected.unwrap(), Point::default());
        for name in ["enter", "backspace", "delete", "cmd-d"] {
            assert!(menu.accepts(&key(name), &rig));
            assert!(!Menu::Save.accepts(&key(name), &rig));
        }
        for name in ["cmd-shift-s", "cmd-p"] {
            assert!(Menu::Save.accepts(&key(name), &rig));
            assert!(!menu.accepts(&key(name), &rig));
        }
        for name in ["space", "d", "cmd-s", "shift-enter", "ctrl-backspace"] {
            assert!(!Menu::Save.accepts(&key(name), &rig));
            assert!(!menu.accepts(&key(name), &rig));
        }
        rig.selected = None;
        assert!(!menu.accepts(&key("delete"), &rig));
    }
}
