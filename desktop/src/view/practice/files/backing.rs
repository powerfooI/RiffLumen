//! Read file properties on the catalog worker. A missing header must never
//! prevent the rest of the library from appearing.
use super::*;

pub(super) struct Info {
    audio: Option<TrackInfo>,
    bytes: Option<u64>,
}

impl Info {
    pub(super) fn read(path: &Path) -> Self {
        Self {
            audio: TrackInfo::read(path).ok(),
            bytes: path.metadata().ok().map(|m| m.len()),
        }
    }
}

fn file_size(bytes: u64) -> String {
    match bytes {
        0..1000 => format!("{bytes} B"),
        1000..1_000_000 => format!("{:.1} KB", bytes as f64 / 1e3),
        1_000_000..1_000_000_000 => format!("{:.1} MB", bytes as f64 / 1e6),
        _ => format!("{:.1} GB", bytes as f64 / 1e9),
    }
}

impl Studio {
    pub(super) fn backing_row(
        &self,
        idx: usize,
        path: &Path,
        info: &Info,
        cx: &mut Context<Self>,
    ) -> Div {
        let r = &self.rig;
        let t = r.session.transport();
        let selected = t.path() == Some(path);
        let audio = info.audio.as_ref();
        // Prefer the decoded length over an estimate for the cued track.
        let duration = if selected {
            Some(Duration::from_secs_f32(t.duration()))
        } else {
            audio.and_then(|a| a.duration)
        };
        let title = path
            .file_stem()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        let ext = path
            .extension()
            .unwrap_or_default()
            .to_string_lossy()
            .to_ascii_uppercase();
        let rate = audio
            .and_then(|a| a.sample_rate)
            .map(|hz| format!("{} kHz", hz as f32 / 1000.));
        let channels = audio.and_then(|a| a.channels).map(|n| match n {
            1 => r.text("Mono", "单声道").to_owned(),
            2 => r.text("Stereo", "立体声").to_owned(),
            _ => format!("{n} {}", r.text("channels", "声道")),
        });
        let file = path.to_owned();
        div().w_full().h(px(50.)).pb_1().child(
            col()
                .id(("audio", idx))
                .size_full()
                .px_2()
                .justify_center()
                .gap_0p5()
                .rounded_md()
                .when(selected, |v| v.bg(rgb(WARM)))
                .child(
                    row()
                        .gap_2()
                        .child(
                            ui::name(title, BODY, if selected { GOLD } else { FG })
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .flex_1(),
                        )
                        .child(
                            mono(
                                duration.map(duration_text).unwrap_or_else(|| "—".into()),
                                12.,
                                if selected { GOLD } else { SILVER },
                            )
                            .flex_shrink_0(),
                        ),
                )
                .child(
                    row()
                        .child(label(ext, CAPTION, DIM).w(px(42.)))
                        .when_some(rate, |v, rate| v.child(label(rate, CAPTION, DIM)))
                        .when_some(channels, |v, ch| {
                            v.child(label(ch, CAPTION, DIM).flex_1().text_right())
                        })
                        .when(audio.is_none(), |v| {
                            v.child(label(
                                r.text("Details unavailable", "无法读取音频信息"),
                                CAPTION,
                                DIM,
                            ))
                        }),
                )
                .when(self.show_hints(), |v| {
                    let mut hint = path
                        .strip_prefix(r.practice_home().join(Category::Backing.folder()))
                        .unwrap_or(path)
                        .to_string_lossy()
                        .into_owned();
                    if let Some(bytes) = info.bytes {
                        hint.push_str(&format!(
                            "\n{}  {}",
                            r.text("File size", "文件大小"),
                            file_size(bytes)
                        ));
                    }
                    if let Some(bits) = audio.and_then(|a| a.bits_per_sample) {
                        hint.push_str(&format!("\n{}  {bits} bit", r.text("Bit depth", "位深")));
                    }
                    v.tooltip(ui::tooltip(hint))
                })
                .when(t.decoding(), |v| v.opacity(0.55))
                .when(!t.decoding(), |v| {
                    v.cursor_pointer()
                        .hover(|s| s.bg(rgb(EDGE)))
                        .on_click(cx.listener(move |s, _, _, cx| s.open_audio(&file, false, cx)))
                }),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unreadable_backings_keep_their_positions_and_sizes() -> rifflumen::Result<()> {
        let dir = tempfile::tempdir()?;
        let broken = dir.path().join("broken.mp3");
        let missing = dir.path().join("missing.wav");
        std::fs::write(&broken, b"bad")?;
        let items = entries(vec![broken.clone(), missing.clone()], false);
        assert_eq!(items.len(), 2);
        for (item, path, bytes) in [(&items[0], broken, Some(3)), (&items[1], missing, None)] {
            assert_eq!(item.path, path);
            let Details::Backing(info) = &item.info else {
                panic!("expected a backing")
            };
            assert!(info.audio.is_none());
            assert_eq!(info.bytes, bytes);
        }
        Ok(())
    }

    #[test]
    fn compact_duration_handles_short_clips_and_long_sessions() {
        assert_eq!(duration_text(Duration::from_millis(500)), "<1s");
        assert_eq!(duration_text(Duration::from_secs(89)), "01:29");
        assert_eq!(duration_text(Duration::from_secs(3725)), "1:02:05");
    }
}
