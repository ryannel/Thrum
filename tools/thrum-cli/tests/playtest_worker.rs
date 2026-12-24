//! Trials of the SDK's own playtest fixture, played by the program `thrum playtest` builds and the
//! runner it uses. The setup script builds the fixture before these cases start.

use std::{
    fs,
    path::{Path, PathBuf},
    time::Duration,
};

use thrum::Recording;
use thrum_playtest::{
    Report, Runner,
    protocol::{End, FailureKind, MARK, Offered, Play, Record, Settings, Trial},
};

use super::dev_fixture;

fn runner(workers: usize) -> Runner {
    Runner {
        program: dev_fixture::playtest(),
        arguments: vec!["play".into()],
        environment: vec![("RAYON_NUM_THREADS".into(), "1".into())],
        directory: std::env::temp_dir(),
        workers,
        stuck_after: Duration::from_secs(2),
        rules: "footpath".into(),
    }
}

fn play(scenario: &str, seed: u64, settings: &serde_json::Value) -> Play {
    Play {
        id: 0,
        scenario: scenario.into(),
        seed,
        settings: serde_json::from_value(settings.clone()).expect("settings"),
        record: None,
    }
}

fn trials(runner: &Runner, plays: &[Play]) -> Vec<Trial> {
    let found = runner.run(plays, |_| {}).expect("a finished run");
    found
        .trials
        .into_iter()
        .map(|trial| trial.expect("a played trial"))
        .collect()
}

fn value(trial: &Trial, name: &str) -> Option<f64> {
    let known = |measure: &&thrum_playtest::protocol::Measure| measure.name == name;
    trial.measures.iter().find(known).expect("a measure").value
}

/// A folder of this test's own, removed with it.
struct Folder(PathBuf);

impl Folder {
    fn new() -> Self {
        let folder = std::env::temp_dir().join(format!("thrum-playtest-{}", std::process::id()));
        fs::create_dir_all(&folder).expect("a folder");
        Self(folder)
    }

    fn file(&self, name: &str) -> PathBuf {
        self.0.join(name).with_extension("thrum-rec")
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _removed = fs::remove_dir_all(&self.0);
    }
}

fn last(file: &Path) -> (u64, String) {
    let run = Recording::read(file).expect("a recording");
    let (tick, digest) = run.digests().last().expect("a tick");
    (tick, format!("{digest:016x}"))
}

#[test]
fn seeds_repeat_on_any_worker_and_a_setting_tells_them_apart() {
    let none = serde_json::json!({});
    let plays: Vec<_> = (0..12)
        .flat_map(|seed| {
            let quick = serde_json::json!({"ground.grip": 2.0});
            [
                play("walk_home", seed, &none),
                play("walk_home", seed, &quick),
            ]
        })
        .collect();
    let alone = trials(&runner(1), &plays);
    assert_eq!(trials(&runner(4), &plays), alone);

    let offered = Offered {
        game: "Footpath".into(),
        rules: "footpath".into(),
        tick_rate: 60,
        scenarios: vec!["walk_home".into()],
        unready: std::collections::BTreeMap::new(),
        defaults: Settings::new(),
        settings: vec![Settings::new(); 2],
    };
    let names = ["grip 1".to_owned(), "grip 2".to_owned()];
    let all: Vec<_> = alone.iter().cloned().map(Some).collect();
    let report = Report::new("walk_home", &offered, &names, 0, &all);
    let falls = report
        .comparisons
        .iter()
        .find(|c| c.measure == "stumbles")
        .unwrap();
    assert_eq!(
        (falls.change.by.pairs, falls.change.better),
        (12, Some(true))
    );

    let first = &alone[0];
    assert_eq!(first.end, End::Goal("home".into()));
    assert!(value(first, "reached").unwrap() >= 10.0);
    // A tick either moves the walker and says so, or it stumbles.
    assert!(value(first, "steps").unwrap() < first.ticks as f64);
    assert!(value(first, "stumbles").unwrap() > 0.0);
    assert_eq!(value(first, "nothing"), None);
    // The goal is declared before these, and they still see the tick that reached it.
    assert_eq!(value(first, "homecomings"), Some(1.0));
    assert_eq!(value(first, "at home"), Some(1.0));
    let seeds: std::collections::BTreeSet<_> = alone.iter().map(|t| &t.digest).collect();
    assert_eq!(
        seeds.len(),
        24,
        "every seed and setting has a world of its own"
    );
}

#[test]
fn a_rule_that_breaks_is_reported_with_its_words_line_and_tick() {
    let with = |fault: &str| play("walk_home", 3, &serde_json::json!({fault: true}));
    let plays = [
        with("ground.pit"),
        with("ground.wall"),
        with("ground.bog"),
        with("ground.blind"),
        play("cheat", 3, &serde_json::json!({})),
        play("walk_home", 3, &serde_json::json!({})),
    ];
    let trials = trials(&runner(2), &plays);
    let failure = |index: usize| trials[index].failure().unwrap();

    let pit = failure(0);
    assert_eq!((pit.kind, pit.tick), (FailureKind::Panicked, 7));
    assert!(
        pit.message.contains("fell into the pit") && pit.message.contains("rules::faults"),
        "{pit:?}"
    );
    assert!(pit.at.as_ref().unwrap().contains("playtest.rs:"), "{pit:?}");
    assert_eq!(trials[0].ticks, 6);

    let wall = failure(1);
    assert_eq!((wall.kind, wall.tick), (FailureKind::Refused, 7));
    assert!(wall.message.contains("a wall is in the way"), "{wall:?}");

    let bog = failure(2);
    assert_eq!((bog.kind, bog.tick), (FailureKind::Stuck, 7));

    // A check runs once its tick is finished, so that tick is the last.
    let blind = failure(3);
    assert_eq!((blind.kind, blind.tick), (FailureKind::Panicked, 7));
    assert_eq!(trials[3].ticks, 7);

    let cheat = failure(4);
    assert!(
        cheat.message.contains("the bot") && cheat.message.contains("changed the world"),
        "{cheat:?}"
    );
    // The worker that hung was replaced, and the other plays went on.
    assert_eq!(trials[5].end, End::Goal("home".into()));
}

#[test]
fn a_recorded_play_holds_the_same_world_and_its_hands_play_other_seeds() {
    let folder = Folder::new();
    let files = ["hands", "set", "broken", "blind"].map(|name| folder.file(name));
    let mut plays = [
        play("walk_home", 5, &serde_json::json!({})),
        play("walk_home", 5, &serde_json::json!({"ground.grip": 1.5})),
        play("walk_home", 5, &serde_json::json!({"ground.pit": true})),
        play("walk_home", 5, &serde_json::json!({"ground.blind": true})),
    ];
    let once = trials(&runner(2), &plays);
    for (play, file) in plays.iter_mut().zip(&files) {
        play.record = Some(Record::whole(file.clone()));
    }
    assert_eq!(
        trials(&runner(2), &plays),
        once,
        "recording a play changes nothing in it"
    );
    for (trial, file) in once.iter().zip(&files) {
        assert_eq!(last(file), (trial.ticks, trial.digest.clone()));
    }
    // Settings are part of the world a recording starts from.
    assert!(!Recording::read(&files[0]).unwrap().starts_from_image());
    assert!(Recording::read(&files[1]).unwrap().starts_from_image());

    let mut again = runner(1);
    again.directory.clone_from(&folder.0);
    let found = trials(
        &again,
        &[5, 6].map(|seed| play("walk_again", seed, &serde_json::json!({}))),
    );
    assert_eq!(
        (found[0].ticks, &found[0].digest),
        (once[0].ticks, &once[0].digest)
    );
    assert_ne!(found[1].digest, once[0].digest);

    // A recording can hold a part of a play, from an image of the world to a tick before its end.
    let part = Record {
        file: files[1].clone(),
        from: 20,
        until: Some(50),
    };
    let mut watched = play("walk_home", 5, &serde_json::json!({}));
    watched.record = Some(part);
    assert_eq!(trials(&runner(1), &[watched])[0], once[0]);
    let (whole, part) = (&files[0], &files[1]);
    assert_eq!(Recording::read(part).unwrap().first_tick(), 20);
    let digests: Vec<_> = Recording::read(whole).unwrap().digests().collect();
    let held: Vec<_> = Recording::read(part).unwrap().digests().collect();
    assert_eq!(held, digests[20..=50]);

    fs::rename(part, whole).unwrap();
    let found = trials(&again, &[play("walk_again", 5, &serde_json::json!({}))]);
    let why = &found[0].failure().unwrap().message;
    assert!(why.contains("starts from an image of the world"), "{why}");
}

#[test]
fn the_worker_says_what_the_game_offers_and_refuses_a_setting_it_does_not_have() {
    let ask = |settings: &str| {
        let output = std::process::Command::new(dev_fixture::playtest())
            .args(["offer", settings])
            .output()
            .unwrap();
        let text = |bytes: &[u8]| String::from_utf8_lossy(bytes).into_owned();
        (text(&output.stdout), text(&output.stderr))
    };
    let (told, _) = ask(r#"[{},{"ground.grip":1.25,"ground.pit":true}]"#);
    let line = told
        .lines()
        .find_map(|line| line.strip_prefix(MARK))
        .unwrap();
    let offered: Offered = serde_json::from_str(line).unwrap();
    assert_eq!(offered.scenarios, ["walk_home", "walk_again", "cheat"]);
    // The recording this one plays is not here, which is said before any play of it.
    assert_eq!(offered.unready.keys().collect::<Vec<_>>(), ["walk_again"]);
    assert_eq!(
        (offered.tick_rate, offered.rules.as_str()),
        (60, "footpath")
    );
    assert_eq!(offered.defaults["ground.grip"], 1.0);
    assert_eq!(offered.settings[1]["ground.grip"], 1.25);
    for (asked, why) in [
        (r#"[{"ground.grp":1}]"#, "ground.grip"),
        (r#"[{"ground.grip":9}]"#, "The nearest is 2"),
        (r#"[{"ground.pit":3}]"#, "ground.pit"),
    ] {
        let (_, told) = ask(asked);
        assert!(told.contains(why), "{asked} was answered with {told}");
    }
}
