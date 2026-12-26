use std::path::{Path, PathBuf};

use thrum_test_support::Scratch;

use crate::{TestGame, prelude::*, save::Backend};

const RECORDS: Slot = Slot::new("records");
const RUN: Slot = Slot::new("run");

#[derive(Save, Default)]
struct Records(u32);

#[derive(Save)]
struct Checkpoint {
    wave: u32,
}

/// `Records` as a later build of the game keeps it.
#[derive(Save, Default)]
#[save(version = 7)]
struct LaterRecords(u32);

/// `Records` with another field, at the version `Records` still has.
#[derive(Save, Default)]
struct OtherRecords(u32, u32);

#[expect(
    clippy::needless_pass_by_value,
    reason = "rule parameters are value loans"
)]
fn capture(records: Res<'_, Records>) -> Checkpoint {
    Checkpoint { wave: records.0 }
}

fn bank(mut records: ResMut<'_, Records>, mut saving: Saving<'_>) {
    records.0 += 1;
    saving.request::<Checkpoint>(RUN);
}

fn game(folder: &Path) -> TestGame {
    let mut game = Game::new("Progress")
        .saved::<Records>(RECORDS)
        .save(capture)
        .scene(|scene: &mut Scene| scene.rules(bank));
    game.description.save_setup.backend = Backend::native(folder.to_owned());
    game.test().expect("test fixture")
}

fn names(folder: &Path) -> Vec<String> {
    let mut names: Vec<_> = std::fs::read_dir(folder)
        .expect("test fixture")
        .map(|entry| {
            entry
                .expect("test fixture")
                .file_name()
                .into_string()
                .expect("test fixture")
        })
        .collect();
    names.sort();
    names
}

fn file(folder: &Path, name: &str) -> PathBuf {
    folder.join(name)
}

fn bytes<T: SaveType>(value: &T) -> Vec<u8> {
    crate::save::SlotBytes::encode(value)
        .expect("test fixture")
        .0
}

#[test]
fn a_slot_the_game_cannot_read_is_kept_beside_the_new_one() {
    let mut damaged = bytes(&Records(40));
    *damaged.last_mut().unwrap() ^= 1;
    for (why, old) in [
        ("damaged", damaged),
        ("a newer version", bytes(&LaterRecords(40))),
        ("another layout", bytes(&OtherRecords(40, 2))),
    ] {
        let folder = Scratch::new("unreadable-slot");
        std::fs::write(file(folder.path(), "records.save"), &old).unwrap();
        std::fs::write(file(folder.path(), "run.save"), &old).unwrap();
        let mut game = game(folder.path());
        assert_eq!(game.saved::<Records>().unwrap().0, 0, "{why}");
        assert_eq!(
            std::fs::read(file(folder.path(), "records.save")).unwrap(),
            old
        );
        game.step().unwrap();
        game.step().unwrap();
        assert_eq!(game.slot::<Records>(RECORDS), Loaded::Ready(Records(2)));
        assert_eq!(
            game.slot::<Checkpoint>(RUN),
            Loaded::Ready(Checkpoint { wave: 2 })
        );
        drop(game);
        assert_eq!(
            names(folder.path()),
            [
                "records.save",
                "records.unreadable.save",
                "run.save",
                "run.unreadable.save"
            ],
            "{why}"
        );
        for kept in ["records.unreadable.save", "run.unreadable.save"] {
            assert_eq!(
                std::fs::read(file(folder.path(), kept)).unwrap(),
                old,
                "{why}"
            );
        }
    }
}

/// Whatever the game does with a slot it could not read, it says so once.
#[test]
fn an_unreadable_slot_is_told_once() {
    let folder = Scratch::new("told-slot");
    std::fs::write(file(folder.path(), "records.save"), "not a save").unwrap();
    std::fs::create_dir(file(folder.path(), "run.save")).unwrap();
    let mut game = game(folder.path());
    for _ in 0..3 {
        game.step().unwrap();
        game.screen().picture(true).unwrap();
    }
    let said = game.screen().diagnostics().join("\n");
    assert_eq!(said.matches("T0314").count(), 2, "{said}");
    for name in ["records.unreadable.save", "run.unreadable.save"] {
        assert!(said.contains(name), "{said}");
    }
    // One code and one remedy: this message's own.
    assert!(!said.contains("T0401") && !said.contains(".."), "{said}");
    drop(game);
    assert!(file(folder.path(), "run.unreadable.save").is_dir());
}

#[test]
fn a_slot_in_the_former_layout_is_read_and_written_again() {
    let folder = Scratch::new("former-slot");
    let path = file(folder.path(), "best.save");
    std::fs::write(&path, crate::save::tests::former(&Records(40)).0).unwrap();
    let mut game = Game::new("Former")
        .saved::<Records>(Slot::new("best"))
        .scene(|_: &mut Scene| {});
    game.description.save_setup.backend = Backend::native(folder.path().to_owned());
    let mut game = game.test().unwrap();
    assert_eq!(game.saved::<Records>().unwrap().0, 40);
    game.step().unwrap();
    assert_eq!(game.screen().diagnostics(), <&[String]>::default());
    drop(game);
    assert_eq!(names(folder.path()), ["best.save"]);
    assert_eq!(std::fs::read(&path).unwrap(), bytes(&Records(40)));
}

/// A stuck disk: the write's own file is a pipe nobody reads yet.
#[cfg(unix)]
#[test]
fn a_tick_does_not_wait_for_the_disk() {
    let folder = Scratch::new("stuck-disk");
    let stuck = file(
        folder.path(),
        &format!(".records.save-{}.tmp", std::process::id()),
    );
    assert!(
        std::process::Command::new("/usr/bin/mkfifo")
            .arg(&stuck)
            .status()
            .unwrap()
            .success()
    );
    let place = folder.path().to_owned();
    let (sent, stepped) = std::sync::mpsc::channel();
    let playing = std::thread::spawn(move || {
        let mut game = game(&place);
        for _ in 0..3 {
            game.step().unwrap();
        }
        sent.send(game.save_status(RECORDS)).unwrap();
        game
    });
    let status = stepped.recv_timeout(std::time::Duration::from_secs(5));
    // Let the write go on whatever happened, so the thread can end.
    let written = std::fs::read(&stuck).unwrap();
    assert_eq!(status, Ok(SaveStatus::Writing));
    assert!((1..=3).any(|wave| written == bytes(&Records(wave))));
    // A pipe cannot be flushed to a disk, so that write fails and the next tick asks again.
    let mut game = playing.join().unwrap();
    game.step().unwrap();
    assert_eq!(game.slot::<Records>(RECORDS), Loaded::Ready(Records(4)));
    drop(game);
    assert_eq!(
        std::fs::read(file(folder.path(), "records.save")).unwrap(),
        bytes(&Records(4))
    );
}

/// A take marks a tick, plays from it and may go back, in a game with progress too.
#[cfg(feature = "dev")]
#[test]
fn a_game_with_slots_can_be_marked_and_sent_back() {
    let folder = Scratch::new("marked-slot");
    let mut game = Game::new("Marked")
        .add(crate::RulesModule::declared(
            module_path!(),
            "crate::game::save::tests",
            Some("marked"),
            None,
            (None, None, "thrum", None),
        ))
        .saved::<Records>(RECORDS)
        .save(capture)
        .scene(|scene: &mut Scene| scene.rules(bank));
    game.description.save_setup.backend = Backend::native(folder.path().to_owned());
    let mut game = game.test().unwrap();
    game.retain_inputs().unwrap();
    game.step().unwrap();
    game.pause();
    game.step().unwrap();
    let start = game.digest();
    let mark = game.dev_mark().unwrap();
    assert_eq!(mark["writes_slots"], true);
    game.unpause();
    game.step_ticks(3).unwrap();
    let after = game.digest();
    let waves = game.saved::<Records>().unwrap().0;
    game.pause();
    game.step().unwrap();
    // The disk is not waited for, and only what it holds can be kept beside the new.
    let writing = |game: &TestGame| {
        let mut slots = [RECORDS, RUN].into_iter();
        slots.any(|slot| game.save_status(slot) == SaveStatus::Writing)
    };
    for _ in 0..60 {
        if !writing(&game) {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
        game.step().unwrap();
    }
    game.dev_rewind(mark["mark"].as_str()).unwrap();
    assert_eq!(game.digest(), start);
    // The slot keeps the later progress beside the new.
    game.unpause();
    game.step_ticks(3).unwrap();
    assert_eq!(
        (game.digest(), waves),
        (after, game.saved::<Records>().unwrap().0)
    );
    drop(game);
    assert_eq!(
        names(folder.path()),
        [
            "records.later.save",
            "records.save",
            "run.later.save",
            "run.save"
        ]
    );
}
