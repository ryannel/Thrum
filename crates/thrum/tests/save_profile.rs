#![expect(
    clippy::needless_pass_by_value,
    reason = "SDK rule parameters are passed by value"
)]

use thrum::{RulesModule, prelude::*};

const BEST: Slot = Slot::new("best");
const RECORDS: Slot = Slot::new("records");

mod rules {
    use super::*;

    #[derive(Save)]
    pub(super) struct Old(pub(super) u32);

    #[derive(Save)]
    #[save(version = 2, from = Old)]
    pub(super) struct Later(pub(super) u32);

    impl From<Old> for Later {
        fn from(old: Old) -> Self {
            Self(old.0 + 1)
        }
    }

    #[derive(Save, Default)]
    #[save(version = 3, from = Later, validate = Best::check)]
    pub(super) struct Best(pub(super) u32);

    impl Best {
        fn check(&self) -> Result {
            if self.0 <= 100 {
                Ok(())
            } else {
                Err(Error::invalid("best", "unearned progress"))
            }
        }
    }

    impl From<Later> for Best {
        fn from(old: Later) -> Self {
            Self(old.0 * 2)
        }
    }

    #[derive(Save, Default)]
    pub(super) struct Records(pub(super) u32);

    pub(super) fn bank(
        mut progress: ResMut<'_, PerPlayer<Best>>,
        mut records: ResMut<'_, Records>,
    ) {
        progress[Player::FIRST].0 += 3;
        records.0 += 1;
    }

    #[derive(Scene, Default)]
    pub(super) struct Course;

    #[derive(Save)]
    pub(super) struct Checkpoint(pub(super) u32);

    pub(super) fn capture(records: Res<'_, Records>) -> Checkpoint {
        Checkpoint(records.0)
    }

    pub(super) fn resume(save: Restored<'_, Checkpoint>, mut records: ResMut<'_, Records>) {
        if let Some(save) = save.get() {
            records.0 = save.0;
        }
    }
}

fn description() -> Game {
    Game::new("Progress")
        .add(RulesModule::declared(
            module_path!(),
            "crate::save_profile::rules",
            Some("profile-tests"),
            None,
            (None, None, "it", None),
        ))
        .saved::<rules::Records>(RECORDS)
        .profile::<rules::Best>(BEST)
        .save(rules::capture)
        .scene(|scene: &mut Scene<rules::Course>| {
            scene.accepts::<rules::Course>();
            scene.on_enter(rules::resume);
            scene.rules(rules::bank);
        })
}

#[test]
fn the_confirmed_local_progress_is_loaded_written_and_rewindable() -> Result {
    let mut game = description()
        .test_setup()
        .with_saved(rules::Records(8))
        .with_profile(rules::Old(4))
        .start()?;
    assert_eq!(game.saved::<rules::Records>()?.0, 8);
    assert_eq!(game.profile::<rules::Best>(Player::FIRST)?.0, 10);
    game.step()?;
    assert_eq!(
        game.slot::<rules::Records>(RECORDS),
        Loaded::Ready(rules::Records(9))
    );
    assert_eq!(
        game.slot::<rules::Best>(BEST),
        Loaded::Ready(rules::Best(13))
    );
    game.rewind(1)?;
    assert_eq!(
        game.slot::<rules::Best>(BEST),
        Loaded::Ready(rules::Best(10))
    );
    let invalid = description()
        .test_setup()
        .with_profile(rules::Old(80))
        .start()?;
    assert_eq!(invalid.profile::<rules::Best>(Player::FIRST)?.0, 0);
    Ok(())
}

#[test]
fn replay_brings_its_own_progress_and_admitted_restore() -> Result {
    let mut game = description()
        .test_setup()
        .with_saved(rules::Records(8))
        .with_profile(rules::Old(4))
        .start()?;
    game.start_recording()?;
    game.step()?;
    game.restore(rules::Course, rules::Checkpoint(73))?;
    game.step()?;
    let run = game.finish_recording().unwrap();
    let location = thrum_test_support::Scratch::new("profile-replay");
    let file = location.join("run.json");
    run.write(&file)?;
    let mut other = description()
        .test_setup()
        .with_saved(rules::Records(170))
        .with_profile(rules::Best(37))
        .start()?;
    // Keep an unrelated player's slot files next to the run. Opening them in
    // a test gives the ordinary startup values, but replay uses its own entry.
    other.step()?;
    let record_path = location.join("records.save");
    let profile_path = location.join("best.save");
    let disk_records = other.save_bytes(RECORDS)?.unwrap();
    let disk_best = other.save_bytes(BEST)?.unwrap();
    std::fs::write(&record_path, &disk_records).unwrap();
    std::fs::write(&profile_path, &disk_best).unwrap();
    let with_disk_values = || {
        description()
            .test_setup()
            .with_save_bytes(RECORDS, std::fs::read(&record_path).unwrap())
            .with_save_bytes(BEST, std::fs::read(&profile_path).unwrap())
    };
    let local = with_disk_values().start()?;
    assert_eq!(local.saved::<rules::Records>()?.0, 171);
    assert_eq!(local.profile::<rules::Best>(Player::FIRST)?.0, 40);
    let replay = with_disk_values().play_recording(&file)?;
    assert_eq!(replay.saved::<rules::Records>()?.0, 74);
    assert_eq!(replay.profile::<rules::Best>(Player::FIRST)?.0, 19);
    assert_eq!(replay.digest(), game.digest());
    assert_eq!(
        replay.slot::<rules::Records>(RECORDS),
        Loaded::Ready(rules::Records(8))
    );
    assert_eq!(
        replay.slot::<rules::Best>(BEST),
        Loaded::Ready(rules::Best(10))
    );
    assert_eq!(std::fs::read(&record_path).unwrap(), disk_records);
    assert_eq!(std::fs::read(&profile_path).unwrap(), disk_best);
    Ok(())
}
