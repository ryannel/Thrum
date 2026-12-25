use std::path::{Path, PathBuf};

use serde_json::json;
use thrum::prelude::*;
use thrum_review::{CaptureRef, FrameInput, Marker, MarkerPoint, Sequence, TakeStore};
use thrum_test_support::Scratch;

use super::{pack, unpack};
use crate::{
    edition, fs,
    mcp::retain::{Kept, RetainedContext, TurnStart, keep},
};

#[derive(Resource, Default)]
struct Climb(i32);

#[derive(Actions)]
struct Steer {
    #[bind(Key::Space)]
    jump: Button,
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "SDK rule parameters are passed by value"
)]
fn climb(steer: Inputs<'_, Steer>, mut climb: ResMut<'_, Climb>) {
    climb.0 += i32::from(steer.of(Player::FIRST).jump.held);
}

/// A copy of the game, as a clone or another Mac has one.
fn copy(scratch: &Path, name: &str, rules: &str) -> PathBuf {
    let folder = scratch.join(name);
    fs::create_dir_all(folder.join("src")).expect("a folder");
    let manifest = "[package]\nname = \"climb\"\nversion = \"0.1.0\"\n\n[workspace]\n";
    fs::write(folder.join("Cargo.toml"), manifest).expect("a manifest");
    fs::write(
        folder.join("src/lib.rs"),
        "mod rules;\nthrum::rules_module!(crate::rules);\n",
    )
    .expect("a library");
    fs::write(folder.join("src/rules.rs"), rules).expect("rules");
    folder
}

/// Play ninety ticks of the game in this folder and keep them, with the picture of tick 60.
fn played(folder: &Path) -> String {
    let rules = edition::saved_rules(folder).expect("rules");
    let module = "crate::review::sent::tests";
    let build = (None, None, "climb", None);
    let declared =
        thrum::RulesModule::declared(module_path!(), module, Some(rules.leak()), None, build);
    let mut game = Game::new("Climb")
        .add(declared)
        .resource(Climb::default())
        .scene(|scene: &mut Scene| scene.rules(climb))
        .test()
        .expect("a game");
    game.step_ticks(30).expect("ticks");
    game.start_recording().expect("recording");
    let digest = game.digest();
    let image = game.__take_reload_handoff().expect("an image");
    game.hold(Steer::JUMP);
    game.step_ticks(60).expect("ticks");
    let run = game.finish_recording().expect("a recording");
    let file = folder.join("run");
    run.write(&file).expect("a file");
    let context = RetainedContext {
        start: TurnStart {
            assets: json!(null),
            settings: json!({"controls": []}),
            tick: 30,
            digest,
            seed: 0,
            image: image.into_bytes(),
        },
        recording_bytes: fs::read(&file).expect("the file"),
        events: vec![json!({"event": "pointed", "tick": 50, "what": {
            "entity": "7", "pixel": [480, 270], "extent": [960, 540],
        }})],
    };
    let frame = FrameInput {
        offset: 30,
        capture: CaptureRef {
            session: 1,
            submission: 9,
            device_generation: 1,
            world_epoch: "0".to_owned(),
            timeline: 0,
        },
        older_tick: 59,
        newer_tick: 60,
        fraction: 0.25,
        drawn_publication: None,
        view: "main".to_owned(),
        extent: [960, 540],
        camera: None,
        elapsed_ms: Some(0.0),
        picture_png: None,
    };
    let kept = Kept {
        label: Some("odd"),
        pinned: false,
        sequence: Sequence::Realtime {
            span_ms: 0.0,
            submitted_frames: 1,
            omitted: 0,
        },
        readings: Vec::new(),
        frames: vec![frame],
    };
    let (id, _) = keep(folder, context, kept).expect("a take");
    let take = TakeStore::open_project(folder)
        .expect("a store")
        .open_take(id)
        .expect("it");
    let point = MarkerPoint::new(0.5, 0.5).expect("a point");
    Marker::for_frame(&take, 0, Some(point))
        .expect("a marker")
        .to_string()
}

#[test]
fn a_play_reaches_another_copy_with_its_moment_and_says_when_the_rules_differ() {
    let holds = Scratch::new("sent");
    let scratch = holds.path();
    let rules = "pub fn climb() {}\n";
    let mine = copy(scratch, "mine", rules);
    let marker = played(&mine);
    let packed = pack(&mine, &marker, None).expect("a file");
    let file = packed["file"].as_str().expect("its path");
    assert_eq!(packed["ticks"], json!([30, 60]));
    assert!(file.ends_with("climb-t60.thrum-play"), "{file}");

    let theirs = copy(scratch, "theirs", rules);
    let opened = unpack(&theirs, file).expect("the same game");
    assert_eq!(
        (&opened["tick"], &opened["same_rules"]),
        (&json!(60), &json!(true))
    );
    assert_eq!(opened["pointed"]["entity"], "7");
    let there: Marker = opened["marker"]
        .as_str()
        .expect("one")
        .parse()
        .expect("a marker");
    assert_ne!(there.to_string(), marker);
    assert_eq!((there.tick, there.fraction), (60, 0.25));
    let store = TakeStore::open_project(&theirs).expect("a store");
    let found = store.resolve(&there).expect("the take");
    assert_eq!(found.point.expect("the point").pixel, [480, 270]);
    let last = store
        .replay_recording(&found.take)
        .expect("it plays")
        .digests()
        .last();
    assert_eq!(last.map(|(tick, _)| tick), Some(60));

    let edited = copy(scratch, "edited", "pub fn climb() { let _higher = 1; }\n");
    let doubtful = unpack(&edited, file).expect("the same game");
    assert_eq!(doubtful["same_rules"], false);
    assert!(
        doubtful["says"]
            .as_str()
            .expect("words")
            .contains("other rules")
    );

    // One that was made wrong names a moment it does not hold.
    let run = TakeStore::read_recording(Path::new(file)).expect("the play");
    let (game, moment) = run.__sent().expect("a sent play");
    let (game, moment) = (
        game.to_owned(),
        moment.replace("\"newer_tick\":60", "\"newer_tick\":99"),
    );
    let wrong = scratch.join("wrong");
    fs::write(&wrong, run.__send(60, &game, &moment).expect("bytes")).expect("a file");
    let why = unpack(&theirs, wrong.to_str().expect("a path")).expect_err("no such tick");
    assert!(why.to_string().contains("sent for tick 99"), "{why}");

    let other = copy(scratch, "other", rules);
    let manifest = fs::read_to_string(other.join("Cargo.toml")).expect("a manifest");
    fs::write(other.join("Cargo.toml"), manifest.replace("climb", "dig")).expect("a manifest");
    let refused = unpack(&other, file).expect_err("another game").to_string();
    assert!(
        refused.contains("`climb`") && refused.contains("`dig`"),
        "{refused}"
    );
}
