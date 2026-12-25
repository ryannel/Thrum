use crate::{Recording, RulesModule, prelude::*};

#[derive(Resource, Default)]
struct Climb(i32);

#[derive(Actions)]
struct Steer {
    #[bind(Key::Space)]
    jump: Button,
}

mod rules {
    use super::{Climb, Steer};
    use crate::prelude::*;

    #[expect(
        clippy::needless_pass_by_value,
        reason = "SDK rule parameters are passed by value"
    )]
    pub(super) fn climb(steer: Inputs<'_, Steer>, mut climb: ResMut<'_, Climb>) {
        climb.0 += 2 * i32::from(steer.of(Player::FIRST).jump.held);
    }
}

fn game(package: &'static str, digest: &'static str) -> Game {
    let module = "crate::game::recording::sent::tests::rules";
    let build = (None, None, package, None);
    Game::new("Climb")
        .add(RulesModule::declared(
            module_path!(),
            module,
            Some(digest),
            None,
            build,
        ))
        .resource(Climb::default())
        .scene(|scene: &mut Scene| scene.rules(rules::climb))
}

fn height(game: &crate::TestGame) -> i32 {
    game.resource::<Climb>().expect("a climb").0
}

/// The bytes of a play of 60 ticks, in which the player climbs from tick 11 to tick 30.
fn climbed() -> Vec<u8> {
    let mut game = game("climb", "one").test().expect("a game");
    game.start_recording().expect("recording");
    game.step_ticks(10).expect("ticks");
    game.hold(Steer::JUMP);
    game.step_ticks(20).expect("ticks");
    game.release(Steer::JUMP);
    game.step_ticks(30).expect("ticks");
    let run = game.finish_recording().expect("a recording");
    run.__send(40, "climb", r#"{"tick":40}"#)
        .expect("a play to send")
}

fn packed(bytes: &[u8]) -> Vec<u8> {
    let mut file = vec![0x1f, 0x8b, 8, 0, 0, 0, 0, 0, 0, 0xff];
    file.extend(miniz_oxide::deflate::compress_to_vec(bytes, 9));
    file.extend(super::checksum(bytes).to_le_bytes());
    file.extend(u32::try_from(bytes.len()).expect("short").to_le_bytes());
    file
}

#[test]
fn a_play_that_was_sent_ends_at_its_moment_and_goes_on_with_whoever_watched() {
    let bytes = climbed();
    let file = packed(&bytes);
    assert!(
        file.len() * 4 < bytes.len(),
        "{} of {}",
        file.len(),
        bytes.len()
    );
    let run = Recording::from_bytes(&file).expect("a sent play");
    assert_eq!(run.__sent(), Some(("climb", r#"{"tick":40}"#.to_owned())));
    assert_eq!(run.digests().last().map(|(tick, _)| tick), Some(40));

    let here = game("climb", "one");
    assert_eq!(here.doubt(&run).expect("the same game"), None);
    let mut game = here.open_recording(run).expect("a watched play");
    while game.playback.is_some() {
        assert!(!game.watched_to_the_end());
        game.replay_commit().expect("the same tick");
    }
    assert!(game.watched_to_the_end());
    assert_eq!((game.committed_tick(), height(&game)), (40, 40));

    game.play_on().expect("played on");
    game.hold(Steer::JUMP);
    game.step_ticks(5).expect("ticks");
    assert_eq!((game.committed_tick(), height(&game)), (45, 50));
}

#[test]
fn a_play_is_doubted_under_other_rules_and_refused_by_another_game() {
    let run = Recording::from_bytes(&climbed()).expect("a sent play");
    let doubt = game("climb", "two").doubt(&run).expect("the same game");
    assert!(doubt.is_some_and(|doubt| doubt.contains("other rules")));
    let other = game("dig", "one").doubt(&run).expect_err("another game");
    let said = other.to_string();
    assert!(said.contains("`climb`") && said.contains("`dig`"), "{said}");
}

#[test]
fn a_damaged_file_says_so() {
    // As every program that packs with gzip reckons it.
    assert_eq!(super::checksum(b"123456789"), 0xcbf4_3926);
    let file = packed(&climbed());
    let cut = [5, 12, file.len() / 2, file.len() - 1].map(|cut| file[..cut].to_vec());
    let flipped = (10..file.len()).step_by(97).map(|at| {
        let mut file = file.clone();
        file[at] ^= 4;
        file
    });
    for damaged in cut.into_iter().chain(flipped) {
        let why = Recording::from_bytes(&damaged).err().expect("a refusal");
        let why = why.to_string();
        assert!(
            why.contains("damaged") && why.contains("sent again"),
            "{why}"
        );
    }
}
