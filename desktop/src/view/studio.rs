//! Secondary studio pages share the main transport and device selectors.
use super::*;
mod recovery;
mod settings;
mod takes;
mod versions;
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
        let (icon, title, back) = match panel {
            HubPanel::Settings => (Icon::Sliders, r.text("Studio settings", "设置中心"), None),
            HubPanel::Setup => (
                Icon::Input,
                r.text("Sound check", "声音检查"),
                Some(HubPanel::Settings),
            ),
            HubPanel::Latency => (
                Icon::Clock,
                r.text("Round-trip latency", "往返延迟校准"),
                Some(HubPanel::Settings),
            ),
            HubPanel::Versions => (
                Icon::Wave,
                r.text("Tone versions", "音色版本"),
                Some(HubPanel::Mixer),
            ),
            HubPanel::Mixer => (Icon::Wave, r.text("Take mixer", "录音混音台"), None),
            HubPanel::Recovery => (
                Icon::Folder,
                r.text("Recording recovery & trash", "录音恢复与回收站"),
                None,
            ),
            HubPanel::Projects => (Icon::Library, r.text("Practice projects", "练习项目"), None),
        };
        let practice = matches!(
            panel,
            HubPanel::Projects | HubPanel::Mixer | HubPanel::Recovery
        );
        let head = row()
            .h(px(40.))
            .flex_shrink_0()
            .gap_2()
            .child(ui::heading(icon, title, if practice { MINT } else { GOLD }))
            .child(div().flex_1())
            .when(practice, |v| {
                v.child(button(
                    "go-practice",
                    ui::shortcut(r.text("Practice", "练习室"), "J"),
                    BLUE,
                    Action::Practice,
                    cx,
                ))
            })
            .when_some(back, |v, page| {
                v.child(button(
                    "go-settings",
                    if page == HubPanel::Mixer {
                        r.text("Mixer", "混音台")
                    } else {
                        r.text("Settings", "设置")
                    },
                    DIM,
                    Action::Hub(Show(page)),
                    cx,
                ))
            })
            .child(self.close_button("close-hub", cx));
        let body = match panel {
            HubPanel::Settings => self.settings_list(cx),
            HubPanel::Setup => self.sound_check(short, cx),
            HubPanel::Latency => self.latency_page(cx),
            HubPanel::Versions => self.versions_view(cx),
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
