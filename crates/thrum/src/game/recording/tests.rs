/// A game that counts its ticks. Only the Mac's shell writes a recording to a file as it plays.
#[cfg(all(feature = "play", target_os = "macos"))]
mod laps {
    use crate::{RulesModule, prelude::*};

    #[derive(Resource, Default)]
    pub(super) struct Laps(pub(super) u32);

    mod rules {
        use super::Laps;
        use crate::prelude::*;

        pub(super) fn lap(mut laps: ResMut<'_, Laps>) {
            laps.0 += 1;
        }
    }

    pub(super) fn game() -> Game {
        Game::new("Laps")
            .add(RulesModule::declared(
                module_path!(),
                "crate::game::recording::tests::laps::rules",
                Some("laps"),
                None,
                (None, None, "thrum-engine", None),
            ))
            .resource(Laps::default())
            .scene(|scene: &mut Scene| scene.rules(rules::lap))
    }
}

#[cfg(all(feature = "play", target_os = "macos"))]
#[test]
fn a_recording_cut_off_in_its_last_line_opens_up_to_the_line_before() {
    use super::Recording;
    use laps::{Laps, game};
    use thrum_test_support::Scratch;

    let folder = Scratch::new("cut-recording");
    let file = folder.join("laps.run");
    let mut played = game().test().unwrap();
    played.record_to_file(&file).unwrap();
    played.step_ticks(5).unwrap();
    drop(played);
    let whole = std::fs::read(&file).unwrap();
    let last = whole[..whole.len() - 1]
        .iter()
        .rposition(|&byte| byte == b'\n')
        .unwrap()
        + 1;
    let zeroed: Vec<u8> = whole[..last].iter().copied().chain([0; 40]).collect();
    for (cut, ticks, short) in [
        (&whole[..], 5, false),
        (&whole[..whole.len() - 1], 5, false),
        (&whole[..whole.len() - 2], 4, true),
        (&whole[..last + 3], 4, true),
        (&whole[..last], 4, false),
        (&zeroed[..], 4, true),
    ] {
        std::fs::write(&file, cut).unwrap();
        let run = Recording::read(&file).unwrap();
        assert_eq!(run.digests().last().unwrap().0, ticks);
        assert_eq!(run.cut_off(), short);
        let mut replayed = game().play_run(run).unwrap();
        replayed.screen().picture(true).unwrap();
        let notices = replayed.screen().diagnostics().join("\n");
        assert_eq!(
            notices.matches("T0904").count(),
            usize::from(short),
            "{notices}"
        );
        assert_eq!(
            u64::from(replayed.resource::<Laps>().unwrap().0),
            ticks,
            "{} of {} bytes",
            cut.len(),
            whole.len()
        );
    }
    // A bad line with whole ones after it was not cut off, and a file cut in its header holds no run.
    let mut damaged = whole.clone();
    damaged[last - 3] = b'?';
    for bad in [&damaged[..], &whole[..30]] {
        std::fs::write(&file, bad).unwrap();
        assert!(Recording::read(&file).is_err());
    }
}

#[cfg(all(feature = "play", target_os = "macos"))]
#[test]
fn a_recording_that_cannot_be_written_ends_and_play_goes_on() {
    use super::Recording;
    use laps::game;
    use thrum_test_support::Scratch;

    let folder = Scratch::new("full-recording");
    let file = folder.join("laps.run");
    let mut played = game().test().unwrap();
    played.record_to_file(&file).unwrap();
    played.step_ticks(2).unwrap();
    // A handle that takes no writes stands in for a disk with no room.
    played.recorded_file.as_mut().unwrap().file = std::fs::File::open(&file).unwrap();
    played.step_ticks(3).unwrap();
    assert_eq!(played.committed_tick(), 5);
    let said = played.screen().diagnostics().join("\n");
    assert_eq!(said.matches("T0905").count(), 1, "{said}");
    assert_eq!(
        Recording::read(&file).unwrap().digests().last().unwrap().0,
        2
    );
}
