use super::*;
use rifflumen::{
    editor::{Binding, ExpressionEnd},
    midi::Message,
    practice::looper::Action as Tape,
    session::PracticeControl,
};
use std::time::Duration;

fn cc(number: u8, value: u8) -> Message {
    Message::Control { number, value }
}

#[test]
fn looper_controls_share_the_practice_clock_and_do_not_arm_the_monitor() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut r = open(dir.path());
    r.act(Loop(LoopCommand::Panel))?;
    assert!(r.page == Page::Looper);
    r.act(PracticeCommand(Jam::Set(PracticeControl::Tempo, 138)))?;
    for key in ["d", "i", "f", "z", "o", "right"] {
        r.act(Loop(LoopCommand::key(key).unwrap()))?;
    }
    let t = r.session.transport();
    let o = t.loop_options();
    assert!(o.wet && o.quantize && o.reverse && o.half);
    assert_eq!(t.mix().bpm, 139);
    assert_eq!(t.drums(), 1);
    r.act(Loop(LoopCommand::Pattern(3)))?;
    r.act(Loop(LoopCommand::key("d").unwrap()))?;
    assert_eq!(r.session.transport().drums(), 0);
    assert!(r.act(Loop(LoopCommand::Tape(Tape::Record))).is_err());
    assert!(r.act(Loop(LoopCommand::Export)).is_err());
    assert!(!r.session.is_monitoring());
    r.act(Open(0))?;
    assert!(r.page == Page::Looper);
    r.act(Practice)?;
    assert_eq!(r.session.transport().mix().bpm, 139);
    Ok(())
}

#[test]
fn offline_cc_mapping_expression_and_individual_removal_round_trip() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut r = open(dir.path());
    let slot = r.selected.unwrap();
    let target = Binding::Parameter { slot, parameter: 4 };
    let switch = Binding::Switch(slot);
    r.act(Midi(MidiCommand::Target(target)))?;
    assert!(r.assign_cc(target, "120").is_err());
    r.assign_cc(target, "11")?;
    r.assign_cc(switch, "64")?;
    for (end, v) in [(ExpressionEnd::Heel, 80), (ExpressionEnd::Toe, 20)] {
        r.act(SetValue(4, v))?;
        r.act(Midi(MidiCommand::Capture(end)))?;
    }
    let before = r.session.history().0;
    r.midi_events([cc(11, 0), cc(11, 127), cc(64, 0)].into_iter(), false)?;
    let fx = slot.pedal(r.session.board()).unwrap();
    assert_eq!(fx.values[4], 20);
    assert!(!fx.enabled);
    assert_eq!(r.session.history().0, before + 1);
    r.act(Midi(MidiCommand::Assign(target, None)))?;
    assert_eq!(target.number(r.session.board()), None);
    assert_eq!(slot.pedal(r.session.board()).unwrap().expression[4], None);
    assert_eq!(switch.number(r.session.board()), Some(64));
    r.act(Undo)?;
    r.save_named("Controller", false)?;
    r.finish()?;
    let r = open(dir.path());
    assert_eq!(target.number(r.session.board()), Some(11));
    assert_eq!(
        slot.pedal(r.session.board()).unwrap().expression[4],
        Some([80, 20])
    );
    assert!(r.midi.connected().is_none());
    Ok(())
}

#[test]
fn suspended_foot_controls_and_explicit_scene_mappings_respect_the_active_page() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut r = open(dir.path());
    r.act(Stage(Cue::Scenes))?;
    r.act(Stage(Cue::Seed))?;
    r.assign_cc(Binding::Scene(2), "90")?;
    assert!(r
        .assign_cc(Binding::Switch(r.selected.unwrap()), "90")
        .is_err());
    r.act(Loop(LoopCommand::Panel))?;
    r.midi_events([cc(90, 127), Message::Program(0)].into_iter(), true)?;
    r.midi_events([cc(90, 127)].into_iter(), false)?;
    assert_eq!(r.stage.scene, 1);
    r.midi_events([cc(90, 0), cc(90, 127)].into_iter(), false)?;
    assert_eq!(r.stage.scene, 2);
    assert!(r.session.board().scene_matches(2));
    r.act(Stage(Cue::Setlist))?;
    r.act(Stage(Cue::Append))?;
    r.act(Open(0))?;
    r.act(Stage(Cue::Append))?;
    r.midi_events([cc(94, 127), cc(94, 127)].into_iter(), false)?;
    assert_eq!(r.stage.song, 0);
    assert_eq!(r.session.board(), &r.shelf.setlist()[0]);
    Ok(())
}

#[test]
fn program_changes_yield_before_file_io_and_resume_the_remaining_controls() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut r = open(dir.path());
    let slot = r.selected.unwrap();
    r.assign_cc(Binding::Switch(slot), "36")?;
    r.save_named("Mapped", false)?;
    settle(&mut r)?;
    let file = (FACTORY.len() + library::PLUGIN_SLOTS) as u8;
    let mut events = [Message::Program(0), Message::Program(file), cc(36, 0)].into_iter();
    r.midi_events(&mut events, false)?;
    assert!(r.loading());
    assert_eq!(r.session.board(), &factory(0));
    assert_eq!(events.len(), 1);
    settle(&mut r)?;
    assert_eq!(r.session.board().name, "Mapped");
    r.midi_events(&mut events, false)?;
    assert!(!slot.pedal(r.session.board()).unwrap().enabled);
    let current = r.session.board().clone();
    r.midi_events([Message::Program(127)].into_iter(), false)?;
    assert!(settle(&mut r).is_err());
    assert_eq!(r.session.board(), &current);
    Ok(())
}

#[test]
#[ignore = "requires a running macOS CoreMIDI server"]
fn virtual_midi_source_learns_controls_and_disconnects() -> Result<()> {
    use coremidi::{Client, PacketBuffer};
    let dir = tempfile::tempdir()?;
    let mut r = open(dir.path());
    let client = Client::new("RiffLumen MIDI check").unwrap();
    let source = client.virtual_source("RiffLumen test pedal").unwrap();
    let id = source.unique_id().unwrap();
    r.act(Midi(MidiCommand::Panel))?;
    assert!(r.midi.ports.iter().any(|p| p.id == id));
    r.act(Midi(MidiCommand::Connect(Some(id))))?;
    let target = r.midi_target().unwrap();
    r.act(Midi(MidiCommand::Learn))?;
    for data in [&[0xb0, 11, 32][..], &[0xb0, 11, 127], &[0xc0, 1]] {
        source.received(&PacketBuffer::new(0, data)).unwrap();
        let expected = Message::parse(data);
        let start = Instant::now();
        while r.midi.last != expected {
            r.poll_midi(false)?;
            assert!(
                start.elapsed() < Duration::from_secs(2),
                "MIDI event timed out"
            );
            std::thread::sleep(Duration::from_millis(3));
        }
        if data[0] == 0xb0 {
            assert_eq!(target.number(r.session.board()), Some(11));
            assert!(r.midi.controller.learn.is_none());
            if data[2] == 127 {
                let pedal = r.selected.unwrap().pedal(r.session.board()).unwrap();
                assert_eq!(pedal.values[0], pedal.kind.parameters()[0].max);
            }
        }
    }
    assert_eq!(r.session.board(), &factory(1));
    // The CC in each failed batch must never reach the still-active preset.
    let target = r.midi_target().unwrap();
    r.assign_cc(target, "11")?;
    let before = r.session.board().clone();
    for cancel in [false, true] {
        for data in [&[0xc0, 127][..], &[0xb0, 11, 0], &[0xc0, 2]] {
            source.received(&PacketBuffer::new(0, data)).unwrap();
        }
        let start = Instant::now();
        while r.midi.queued() < 3 {
            assert!(start.elapsed() < Duration::from_secs(2));
            std::thread::sleep(Duration::from_millis(3));
        }
        while !r.loading() {
            assert!(start.elapsed() < Duration::from_secs(2));
            r.poll_midi(false)?;
        }
        if cancel {
            r.act(Back)?;
        }
        assert_eq!(settle(&mut r).is_ok(), cancel);
        assert_eq!(r.session.board(), &before);
        assert_eq!(r.midi.queued(), 1);
        if !cancel {
            // Keep the same test board for the cancellation case.
            r.poll_midi(true)?;
        }
    }
    r.poll_midi(false)?;
    assert_eq!(r.session.board(), &factory(2));
    r.act(Midi(MidiCommand::Connect(None)))?;
    assert_eq!(r.midi.connected(), None);
    assert_eq!(r.midi.last, None);
    Ok(())
}

#[test]
fn stage_keeps_midi_song_navigation_scenes_and_tuner_in_sync() -> Result<()> {
    use Cue::*;
    let tmp = tempfile::tempdir()?;
    let mut r = open(tmp.path());
    r.act(Stage(Seed))?;
    r.act(Stage(Append))?;
    r.act(Open(0))?;
    r.act(Stage(Append))?;
    r.act(Stage(Live))?;
    assert!(r.page == Page::Live);
    assert!(!r.stage.unlisted);
    r.midi_events([cc(93, 127), cc(93, 0)].into_iter(), false)?;
    assert_eq!(r.stage.song, 0);
    assert_eq!(r.session.board().name, "STRIKE");
    r.act(Stage(Recall(2)))?;
    assert!(r.session.board().scene_matches(2));
    r.act(Tuner)?;
    assert!(r.stage.live_tuner && r.session.muted());
    r.act(Back)?;
    assert!(r.page == Page::Live && !r.session.muted());
    r.act(Mute)?;
    r.act(Tuner)?;
    r.act(Tuner)?;
    assert!(r.page == Page::Live && r.session.muted());
    r.midi_events([cc(94, 127), cc(94, 0)].into_iter(), false)?;
    assert_eq!(r.stage.song, 1);
    assert_eq!(r.session.board().name, "CLEAN");
    r.act(PracticeCommand(Jam::Click))?;
    assert!(r.session.transport().mix().click > 0);
    r.act(Stage(Live))?;
    assert!(r.page == Page::Parameters && !r.session.has_audio_output());
    r.act(Open(2))?;
    r.act(Stage(Live))?;
    assert!(r.stage.unlisted);
    r.midi_events([Message::Program(0)].into_iter(), false)?;
    assert!(!r.stage.unlisted && r.stage.song == 1);
    r.midi_events([Message::Program(2)].into_iter(), false)?;
    assert!(r.stage.unlisted);
    r.midi_events([cc(94, 127), cc(94, 0)].into_iter(), false)?;
    assert_eq!(r.session.board().name, "STRIKE");
    Ok(())
}
