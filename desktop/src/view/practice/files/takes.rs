//! Recording metadata is read once by the catalog worker, never while drawing.
use super::*;

#[derive(Default)]
pub(super) struct Info {
    number: Option<usize>,
    time: Option<LocalTime>,
    duration: Option<String>,
}

struct LocalTime {
    short: String,
    full: String,
}

fn recording_stamp(path: &Path) -> Option<u64> {
    let (stamp, _) = path.file_stem()?.to_str()?.split_once('-')?;
    if stamp.len() != 13 || !stamp.bytes().all(|c| c.is_ascii_digit()) {
        return None;
    }
    stamp.parse().ok()
}

fn local_time(seconds: u64) -> Option<LocalTime> {
    let seconds = libc::time_t::try_from(seconds).ok()?;
    let mut time = std::mem::MaybeUninit::<libc::tm>::uninit();
    // SAFETY: localtime_r writes the caller-owned tm on success. Both pointers
    // remain valid for the call and we never read the result on failure.
    let t = unsafe {
        if libc::localtime_r(&seconds, time.as_mut_ptr()).is_null() {
            return None;
        }
        time.assume_init()
    };
    let short = format!(
        "{:02}/{:02} {:02}:{:02}",
        t.tm_mon + 1,
        t.tm_mday,
        t.tm_hour,
        t.tm_min
    );
    let full = format!("{}/{short}:{:02}", t.tm_year + 1900, t.tm_sec);
    Some(LocalTime { short, full })
}

fn duration(path: &Path) -> Option<String> {
    let wav = hound::WavReader::open(path).ok()?;
    let rate = wav.spec().sample_rate;
    let seconds = wav.duration().checked_div(rate)?;
    Some(if seconds >= 3600 {
        format!(
            "{}:{:02}:{:02}",
            seconds / 3600,
            seconds / 60 % 60,
            seconds % 60
        )
    } else if seconds == 0 && wav.duration() != 0 {
        "<1s".into()
    } else {
        format!("{:02}:{:02}", seconds / 60, seconds % 60)
    })
}

impl Info {
    pub(super) fn read(path: &Path, wet: Option<&Path>, number: usize) -> Self {
        // Both the recorder and offline renders prefix filenames with Unix ms.
        // Use file modification time only for files without that timestamp.
        let stamp = recording_stamp(path);
        let seconds = stamp.map(|v| v / 1000).or_else(|| {
            path.metadata()
                .ok()?
                .modified()
                .ok()?
                .duration_since(std::time::UNIX_EPOCH)
                .ok()
                .map(|d| d.as_secs())
        });
        Self {
            number: stamp.map(|_| number),
            time: seconds.and_then(local_time),
            duration: duration(path).or_else(|| wet.and_then(duration)),
        }
    }
}

impl Files {
    fn toggle_take(&mut self, index: usize) {
        if index >= self.items.len() || !self.takes {
            return;
        }
        self.reveal_expanded = false;
        if let Some(old) = self.expanded.take() {
            self.list.splice(old..old + 1, 1);
            if old == index {
                return;
            }
        }
        self.expanded = Some(index);
        self.reveal_expanded = true;
        self.list.splice(index..index + 1, 1);
    }
}

impl Studio {
    pub(super) fn take_row(&self, idx: usize, item: &Item, cx: &mut Context<Self>) -> Div {
        let r = &self.rig;
        let t = r.session.transport();
        let meta = r.recording_info(&item.path);
        let starred = meta.is_some_and(|m| m.star);
        let info = &item.info;
        let title = meta
            .map(|m| m.name.clone())
            .filter(|name| !name.is_empty())
            .unwrap_or_else(|| match info.number {
                Some(n) => format!("{} {n:02}", r.text("Take", "录音")),
                None => item
                    .path
                    .file_stem()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .trim_end_matches("-dry")
                    .trim_end_matches("-wet")
                    .to_owned(),
            });
        let backing = meta.and_then(|m| m.backing.as_deref());
        let track = backing
            .and_then(Path::file_stem)
            .map(|s| s.to_string_lossy().into_owned());
        let missing = if meta.is_some() {
            r.text("No backing", "无伴奏")
        } else {
            r.text("Backing unknown", "伴奏未记录")
        };
        let date = info.time.as_ref().map_or_else(
            || "—".into(),
            |time| {
                if info.number.is_some() {
                    time.short.clone()
                } else {
                    format!("{} {}", r.text("File", "文件"), time.short)
                }
            },
        );
        let expanded = self.practice.files.expanded == Some(idx);
        let active = t.path() == Some(&item.path)
            || item.wet.as_deref().is_some_and(|wet| t.path() == Some(wet));
        let enabled = !t.decoding() && !r.recording();
        // Resume the current source, otherwise audition the recorded sound.
        let resume = active && r.session.can_play();
        let preview = item.wet.as_ref().unwrap_or(&item.path).clone();
        let playing = resume && r.playing();
        let play_hint = if playing {
            r.text("Pause", "暂停")
        } else if resume {
            r.text("Resume", "继续播放")
        } else if dry(&preview) {
            r.text("Play dry input", "试听原始干声")
        } else {
            r.text("Play recorded sound", "试听录制湿声")
        };
        let play = ui::button(
            ("preview-take", idx),
            if playing { Icon::Pause } else { Icon::Play },
            if active { MINT } else { SILVER },
            enabled,
            cx.listener(move |s, _, _, cx| {
                if resume {
                    s.apply(Action::PracticeCommand(Jam::Play(Playback::Toggle)), cx);
                } else {
                    s.open_audio(&preview, false, cx);
                }
            }),
        )
        .size(px(28.))
        .rounded_full()
        .when(active, |v| v.bg(rgb(MINT_BG)))
        .tooltip(ui::tooltip(play_hint));

        let summary = row()
            .id(("take-details", idx))
            .min_w_0()
            .flex_1()
            .h_full()
            .gap_1p5()
            .cursor_pointer()
            .child(
                col()
                    .min_w_0()
                    .flex_1()
                    .gap_0p5()
                    .child(
                        row()
                            .gap_1()
                            .when(starred, |v| v.child(Icon::Star { filled: true }.draw(GOLD)))
                            .child(
                                ui::name(title.clone(), BODY, if active { MINT } else { FG })
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .flex_1(),
                            )
                            .child(mono(date, CAPTION, DIM).flex_shrink_0()),
                    )
                    .child(
                        row()
                            .gap_1()
                            .map(|v| match track {
                                Some(track) => v
                                    .child(
                                        label(r.text("Backing", "伴奏"), CAPTION, BLUE)
                                            .flex_shrink_0(),
                                    )
                                    .child(ui::name(track, 12., SILVER).flex_1()),
                                None => v.child(ui::name(missing, 12., DIM).flex_1()),
                            })
                            .when_some(info.duration.clone(), |v, length| {
                                v.child(mono(length, CAPTION, DIM).flex_shrink_0())
                            }),
                    ),
            )
            .child(
                if expanded { Icon::Down } else { Icon::Right }.draw(if expanded {
                    BLUE
                } else {
                    SOFT
                }),
            )
            .tooltip(ui::tooltip({
                let file = item.path.file_name().unwrap_or_default().to_string_lossy();
                let backing = backing.and_then(Path::file_name).map_or_else(
                    || missing.to_owned(),
                    |s| format!("{}  {}", r.text("Backing", "伴奏"), s.to_string_lossy()),
                );
                let stamp = info.time.as_ref().map_or_else(String::new, |time| {
                    let label = if info.number.is_some() {
                        r.text("Recorded", "录制于")
                    } else {
                        r.text("Modified", "修改于")
                    };
                    format!("\n{label}  {}", time.full)
                });
                format!("{title}\n{backing}{stamp}\n{file}")
            }))
            .on_click(cx.listener(move |s, _, _, cx| {
                s.practice.files.toggle_take(idx);
                cx.notify();
            }));

        col().w_full().pb_1().child(
            col()
                .w_full()
                .rounded_md()
                .px_1p5()
                .when(expanded, |v| v.bg(rgb(WELL)))
                .when(!expanded && active, |v| v.bg(rgb(TILE)))
                .child(
                    row()
                        .h(px(50.))
                        .gap_2()
                        .rounded_md()
                        .hover(|s| s.bg(rgb(TILE)))
                        .child(play)
                        .child(summary),
                )
                .when(expanded, |v| {
                    v.child(self.take_actions(idx, item, enabled, cx))
                }),
        )
    }

    fn take_actions(&self, idx: usize, item: &Item, enabled: bool, cx: &mut Context<Self>) -> Div {
        let r = &self.rig;
        let t = r.session.transport();
        let original = dry(&item.path).then_some(&item.path);
        let wet = if original.is_some() {
            item.wet.as_ref()
        } else {
            Some(&item.path)
        };
        let mut actions = row().gap_1().pb_2();
        for (id, path, title, hint, tint) in [
            (
                "dry",
                original,
                r.text("Dry", "干声"),
                r.text("Dry input without effects", "原始干声，无效果"),
                MINT,
            ),
            (
                "wet",
                wet,
                r.text("Wet", "湿声"),
                r.text("Wet as recorded", "录制时的音色"),
                GOLD,
            ),
            (
                "reamp-take",
                original,
                r.text("Reamp", "过效果链"),
                r.text("Dry through current rig", "干声通过当前效果链"),
                LILAC,
            ),
        ] {
            let Some(file) = path.cloned() else { continue };
            let reamp = id == "reamp-take";
            let active = t.reamp() == reamp && t.path() == Some(&file);
            actions = actions.child(
                ui::button(
                    (id, idx),
                    title,
                    tint,
                    enabled && (!active || r.session.can_play()),
                    cx.listener(move |s, _, _, cx| {
                        if active {
                            s.apply(Action::PracticeCommand(Jam::Play(Playback::Toggle)), cx);
                        } else {
                            s.open_audio(&file, reamp, cx);
                        }
                    }),
                )
                .h(px(28.))
                .px_0()
                .flex_grow()
                .when(active, |v| {
                    v.bg(gpui::rgba((tint << 8) | 0x25))
                        .border_1()
                        .border_color(rgb(tint))
                })
                .tooltip(ui::tooltip(hint)),
            );
        }
        if item.wet.is_some() {
            let file = item.path.clone();
            actions = actions.child(
                ui::button(
                    ("mix-take", idx),
                    r.text("Mix", "混音"),
                    FG,
                    enabled,
                    cx.listener(move |s, _, _, cx| {
                        if let Err(e) = s.rig.select_take(file.clone()) {
                            s.report(e.as_ref(), cx);
                        }
                        s.sync(cx);
                    }),
                )
                .h(px(28.))
                .px_0()
                .flex_grow(),
            );
        }
        actions
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recording_time_comes_from_the_file_name_even_after_copying() {
        for suffix in ["dry", "wet", "reamp-dry", "loop-wet"] {
            let path = PathBuf::from(format!("1700000000123-{suffix}.wav"));
            let info = Info::read(&path, None, 4);
            assert_eq!(info.number, Some(4));
            assert_eq!(
                info.time.unwrap().full,
                local_time(1_700_000_000).unwrap().full
            );
            assert!(info.duration.is_none());
        }
        assert_eq!(recording_stamp(Path::new("2026-03-24-demo.wav")), None);
        assert_eq!(recording_stamp(Path::new("170000000012x-dry.wav")), None);
    }

    #[test]
    fn missing_or_broken_headers_do_not_hide_a_playable_partner() -> rifflumen::Result<()> {
        let dir = tempfile::tempdir()?;
        let dry = dir.path().join("demo-dry.wav");
        let wet = dir.path().join("demo-wet.wav");
        std::fs::write(&dry, b"not a WAV")?;
        let mut writer = hound::WavWriter::create(
            &wet,
            hound::WavSpec {
                channels: 2,
                sample_rate: 1000,
                bits_per_sample: 16,
                sample_format: hound::SampleFormat::Int,
            },
        )?;
        for _ in 0..2 * 62_000 {
            writer.write_sample(0_i16)?;
        }
        writer.finalize()?;
        let info = Info::read(&dry, Some(&wet), 1);
        assert_eq!(info.duration.as_deref(), Some("01:02"));
        assert!(info.time.is_some() && info.number.is_none());
        Ok(())
    }

    #[test]
    fn opening_another_take_collapses_the_old_one_without_changing_list_count() {
        let mut files = Files {
            takes: true,
            items: entries(vec!["1-dry.wav".into(), "2-dry.wav".into()], true),
            ..Default::default()
        };
        files.list.reset(files.items.len());
        files.toggle_take(0);
        assert_eq!(files.expanded, Some(0));
        files.toggle_take(1);
        assert_eq!(files.expanded, Some(1));
        files.toggle_take(1);
        assert_eq!(files.expanded, None);
        assert_eq!(files.list.item_count(), 2);
    }
}
