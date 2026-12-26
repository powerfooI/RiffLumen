//! Secondary studio pages share the main transport and device selectors.
use super::*;
mod recovery;
mod settings;
mod takes;
use Command::*;

fn group(icon: Icon, title: &str, detail: impl Into<gpui::SharedString>, tint: u32) -> Div {
    row()
        .w_full()
        .flex_shrink_0()
        .gap_3()
        .p_3()
        .rounded_lg()
        .bg(rgb(SURFACE))
        .child(ui::emblem(icon, tint))
        .child(
            col()
                .flex_1()
                .min_w_0()
                .gap_1()
                .child(ui::name(title.to_owned(), 14., FG))
                .child(ui::name_block(detail, 12., DIM)),
        )
}

impl Studio {
    pub(super) fn hub_view(&self, panel: HubPanel, short: bool, cx: &mut Context<Self>) -> Div {
        let r = &self.rig;
        let head = match panel {
            HubPanel::Setup | HubPanel::Latency => self.settings_header(cx),
            HubPanel::Settings => row()
                .h(px(40.))
                .flex_shrink_0()
                .justify_between()
                .child(ui::heading(
                    Icon::Sliders,
                    r.text("Studio settings", "工作室设置"),
                    GOLD,
                ))
                .child(self.close_button("close-hub", cx)),
            HubPanel::Mixer | HubPanel::Recovery | HubPanel::Projects => {
                let (icon, title) = match panel {
                    HubPanel::Mixer => (Icon::Wave, r.text("Take mixer", "录音混音台")),
                    HubPanel::Recovery => (
                        Icon::Folder,
                        r.text("Recording recovery & trash", "录音恢复与回收站"),
                    ),
                    _ => (Icon::Library, r.text("Practice projects", "练习存档")),
                };
                let label = if r.back_page() == Page::Hub(HubPanel::Projects) {
                    r.text("Back to projects", "返回练习存档")
                } else {
                    r.text("Back to practice", "返回练习室")
                };
                row()
                    .h(px(40.))
                    .flex_shrink_0()
                    .justify_between()
                    .child(ui::heading(icon, title, MINT))
                    .child(button(
                        "back-practice",
                        Icon::Left.shortcut(label, "Esc"),
                        BLUE,
                        Action::Back,
                        cx,
                    ))
            }
        };
        let body = match panel {
            HubPanel::Settings => self.settings_list(cx),
            HubPanel::Setup => self.sound_check(short, cx),
            HubPanel::Latency => self.latency_page(cx),
            HubPanel::Mixer => self.take_mixer(short, cx),
            HubPanel::Projects => self.project_list(cx),
            HubPanel::Recovery => self.recovery_page(cx),
        };
        col()
            .mx_5()
            .mb_4()
            .flex_1()
            .min_h_0()
            .gap_3()
            .child(head)
            .child(
                col()
                    .id(("studio-page", panel as usize))
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .child(body),
            )
    }
}
