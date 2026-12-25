//! Searches of a small level that is sound until a setting plants one fault in it, played by the
//! program `thrum playtest --explore` builds. The setup script builds it before these cases start.

use std::{
    fs,
    path::{Path, PathBuf},
    time::Duration,
};

use thrum::Recording;
use thrum_playtest::{
    Runner,
    explore::{Ask, Explored, Fault, Finding, Kept},
    protocol::{FailureKind, Settings},
};

use super::dev_fixture;

/// A folder of this test's own, removed with it.
struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Self {
        let name = format!("thrum-explore-{name}-{}", std::process::id());
        let folder = std::env::temp_dir().join(name);
        fs::create_dir_all(&folder).expect("a folder");
        Self(folder)
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _gone = fs::remove_dir_all(&self.0);
    }
}

fn ask(fault: Option<&str>, folder: &Folder) -> Ask {
    let fault = fault.map(|fault| (format!("cellar.{fault}"), true.into()));
    Ask {
        version: "one".into(),
        seed: 0,
        ticks: 16_000,
        seconds: 60.0,
        settings: fault.into_iter().collect::<Settings>(),
        scenario: None,
        goal: Some("Supper.lamps".into()),
        jobs: 2,
        stuck_after: 5.0,
        skip: Vec::new(),
        slowly: None,
        until: None,
        folder: folder.0.clone(),
        before: None,
    }
}

fn search(ask: Ask) -> Explored {
    let runner = Runner {
        program: dev_fixture::explore(),
        arguments: Vec::new(),
        environment: vec![("RAYON_NUM_THREADS".into(), "1".into())],
        directory: std::env::temp_dir(),
        workers: ask.jobs,
        stuck_after: Duration::from_secs_f64(ask.stuck_after),
        rules: "cellar".into(),
    };
    runner.search(ask, |_| {}).expect("a finished search")
}

/// The only finding, whatever the clock of a busy computer adds to it.
fn only(explored: &Explored) -> &Finding {
    let mut found = explored
        .findings
        .iter()
        .filter(|finding| finding.fault != Fault::Slow);
    let only = found.next().expect("a finding");
    assert_eq!(found.next(), None, "{:?}", explored.findings);
    only
}

/// The recording of a finding ends at the tick it names.
fn last_tick(file: &Path) -> u64 {
    let recording = Recording::read(file).expect("a recording");
    recording.digests().last().expect("a tick").0
}

#[test]
fn a_sound_level_is_finished_and_nothing_is_wrong_with_it() {
    let folder = Folder::new("sound");
    let mut asked = ask(None, &folder);
    let explored = search(asked.clone());
    assert!(
        explored.findings.iter().all(|f| f.fault == Fault::Slow),
        "{:?}",
        explored.findings
    );
    let lit = explored
        .milestones
        .iter()
        .find(|m| m.word == "Supper.lamps")
        .expect("the lamp");
    assert_eq!((lit.value.as_str(), lit.goal), ("1", true));
    let file = lit.recording.as_ref().expect("the way there");
    assert_eq!(last_tick(file), lit.tick);
    let level = &explored.levels[0];
    let lamp = level
        .things
        .iter()
        .find(|thing| thing.name == "Lamp")
        .expect("the lamp");
    assert!(lamp.reached && !level.above);

    // Threads change how long it takes and nothing else.
    asked.jobs = 5;
    let mut again = search(asked);
    let quiet = |mut explored: Explored| {
        explored.findings.clear();
        serde_json::to_value(explored).expect("a report")
    };
    again.cut_short = explored.cut_short;
    assert_eq!(quiet(again), quiet(explored));
}

#[test]
fn a_hole_and_a_ledge_too_high_are_found() {
    let folder = Folder::new("level");
    let holed = search(ask(Some("hole"), &folder));
    let hole = only(&holed);
    assert_eq!(hole.fault, Fault::FellOut);
    let at = hole.at.expect("a place");
    assert!(
        (12.0..16.0).contains(&at[0]),
        "the hole is from 13 to 15: {at:?}"
    );
    assert_eq!(
        last_tick(hole.recording.as_ref().expect("a play")),
        hole.tick
    );

    let high = search(ask(Some("high"), &folder));
    assert!(high.milestones.iter().all(|milestone| !milestone.goal));
    let never = &high.levels[0].never[0];
    assert_eq!(never.holds, ["Lamp"]);
    assert!((2.5..3.5).contains(&never.off[1]), "{never:?}");
}

#[test]
fn a_level_in_space_is_searched_and_so_is_a_screen() {
    let folder = Folder::new("attic");
    let mut asked = ask(Some("hole"), &folder);
    (asked.scenario, asked.goal) = (Some("attic".into()), None);
    asked.ticks = 10_000;
    let explored = search(asked.clone());
    let hole = explored
        .findings
        .iter()
        .find(|finding| finding.fault == Fault::FellOut);
    let at = hole.expect("the missing wall").at.expect("a place");
    assert!(at[0] > 5.0, "the wall is missing at 6: {at:?}");
    let level = &explored.levels[0];
    let [stood, all] = level.standing.expect("places to stand");
    assert!(level.above && level.ground.is_some() && stood > 50 && all < 400);

    // Nobody walks here, and only pressing the button on the screen does anything.
    asked.scenario = Some("porch".into());
    asked.ticks = 2_000;
    let explored = search(asked);
    let goal = explored.milestones.iter().find(|milestone| milestone.goal);
    assert_eq!(goal.expect("an answer").word, "goal somebody came");
}

#[test]
fn a_door_that_shuts_behind_the_player_is_found_with_the_way_in() {
    let folder = Folder::new("door");
    let explored = search(ask(Some("lock"), &folder));
    let shut = only(&explored);
    assert_eq!(shut.fault, Fault::ShutIn);
    assert!(shut.at.expect("a place")[0] < 3.0, "{shut:?}");
}

#[test]
fn a_rule_that_seldom_slips_is_found() {
    let folder = Folder::new("slip");
    let explored = search(ask(Some("slip"), &folder));
    let slip = only(&explored);
    assert_eq!(slip.fault, Fault::Broke(FailureKind::Panicked));
    assert!(slip.what.contains("slipped on a pea"));
    assert!(slip.line.as_ref().expect("a line").contains("explore.rs"));
    assert_eq!(slip.problem, None);
}

#[test]
fn a_world_that_does_not_repeat_and_a_body_thrown_out_of_it_are_told() {
    let folder = Folder::new("stray");
    let mut asked = ask(Some("leak"), &folder);
    asked.ticks = 6_000;
    let leaks = search(asked.clone());
    assert!(
        leaks
            .findings
            .iter()
            .any(|finding| finding.fault == Fault::Differs),
        "{:?}",
        leaks.findings
    );
    asked.settings = [("cellar.fling".to_owned(), true.into())].into();
    assert_eq!(only(&search(asked)).fault, Fault::Infinite);
}

#[test]
fn a_tick_that_ends_the_program_is_got_past() {
    let folder = Folder::new("crash");
    let mut asked = ask(Some("crash"), &folder);
    asked.ticks = 5_000;
    let crashed = search(asked);
    // The rule does it to whoever gets into the pantry, so the search stops there and says so.
    assert!(crashed.gave_up);
    assert_eq!(only(&crashed).fault, Fault::Broke(FailureKind::Stopped));
}

#[test]
fn a_tick_that_never_ends_is_got_past() {
    let folder = Folder::new("hang");
    let mut asked = ask(Some("hang"), &folder);
    asked.ticks = 5_000;
    asked.stuck_after = 1.0;
    let hung = search(asked);
    let hung = only(&hung);
    assert_eq!(hung.fault, Fault::Broke(FailureKind::Stuck));
    let file = hung.recording.as_ref().expect("a play");
    assert_eq!(last_tick(file), hung.tick);
}

#[test]
fn what_an_edit_put_out_of_reach_is_told_with_the_old_way() {
    let folder = Folder::new("since");
    let _before = search(ask(None, &folder));
    // The settings stand for an edit here, so what was kept is made to be of the same ones.
    let kept = fs::read(folder.0.join("kept.json")).expect("what was kept");
    let mut kept: Kept = serde_json::from_slice(&kept).expect("a kept search");
    let mut asked = ask(Some("high"), &folder);
    kept.settings.clone_from(&asked.settings);
    let before = folder.0.join("before.json");
    fs::write(&before, serde_json::to_vec(&kept).expect("json")).expect("a file");
    asked.version = "two".into();
    asked.ticks = 10_000;
    asked.before = Some(before);
    let since = search(asked).since.expect("a comparison");
    assert_eq!(since.version, "one");
    let gone: Vec<_> = since.gone.iter().map(|gone| gone.word.as_str()).collect();
    assert!(gone.contains(&"Supper.lamps"), "{gone:?}");
    let lost = &since.lost[0];
    assert!((16.0..21.0).contains(&lost.at[0]), "the ledge: {lost:?}");
    assert!(lost.recording.as_ref().is_some_and(|file| file.exists()));
}
