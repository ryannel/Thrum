//! The reference errand reproduces its retained digests and witnesses (WP11.6).

const RETAINED: &str = include_str!("fixtures/errand-digests.txt");

fn check(straight: bool, parallel: bool) {
    let result = herd_3d::run_errand(straight, parallel, None);
    assert_eq!(
        RETAINED.lines().count(),
        result.timeline.len(),
        "errand trace length"
    );
    for (i, (digest, retained)) in result.timeline.iter().zip(RETAINED.lines()).enumerate() {
        let tick = i + 1;
        assert_eq!(
            format!("{tick} {digest:016x}"),
            retained,
            "errand tick {tick}"
        );
    }
    assert_eq!(result.two_carrier_ticks, 0, "no thing has two carriers");
    assert_eq!(
        result.missing_load_ticks, 0,
        "every load carried or in world"
    );
    assert_eq!(
        result.intent_for_game_moved_ticks, 0,
        "no intent for a body moved by the game"
    );
    assert!(
        result.porter_flags.porter1_interrupted_carrying,
        "porter 1 interrupted while carrying"
    );
    assert_eq!(
        result.porter1_held_after_interrupt_ticks, 0,
        "porter 1 holds nothing after interrupt"
    );
    assert!(
        result.porter_flags.porter0_interrupted_on_crossing,
        "porter 0 interrupted while crossing"
    );
    assert!(
        result.porter_flags.porter0_finished_crossing_before_flee,
        "porter 0 finished crossing before next routine began"
    );
    assert!(
        result.despawned_porter_load_exists,
        "despawned porter 2 load still exists"
    );
    assert!(
        result.watchman_held_across_two_routines,
        "watchman kept spot across two routines"
    );
    assert_eq!(
        result.watchman_lost_spot_ticks, 0,
        "watchman held spot every tick after reaching it"
    );
    assert_eq!(
        result.animal_exit_ticks, 14,
        "bedded animal played full 14-tick exit activity"
    );
    assert_eq!(
        result.animal_moved_during_exit_ticks, 0,
        "bedded animal place unchanged during exit activity"
    );
    assert!(
        result.overlay_glanced_while_main_ran > 0,
        "overlay looked at walker while main step ran on"
    );
    assert_eq!(
        result.main_ended_by_overlay, 0,
        "zero main steps ended by overlay"
    );
    assert!(result.default_crossing_ticks > 0, "default crossing ran");
    assert!(result.gate_opened_events > 0, "default gate opened");
    if straight {
        assert_eq!(result.changed_rewinds, 0);
    } else {
        assert_eq!(
            result.changed_rewinds, 1,
            "rewind across crossing changed a digest"
        );
    }
    assert_eq!(
        result.parallel_jobs > 0,
        parallel && !cfg!(target_arch = "wasm32")
    );
}

#[test]
fn recorded_errand_reproduces_every_retained_tick_after_replay() {
    check(false, false);
}

#[test]
fn straight_errand_reproduces_the_retained_ticks() {
    check(true, false);
}

#[test]
fn parallel_errand_reproduces_the_retained_ticks_after_replay() {
    check(false, true);
}

#[test]
fn why_errand_prints_crossing_overlay_and_exit() {
    let crossing = npc_run::why_errand(Some(0), Some(50));
    assert!(crossing.contains("Climb ladder"), "{crossing}");
    assert!(crossing.contains("crossing holds choice"), "{crossing}");
    assert!(crossing.contains("moved by game"), "{crossing}");

    let animal = npc_run::why_errand(Some(herd_3d::ANIMAL_SLOT), Some(52));
    assert!(animal.contains("getting up"), "{animal}");
    assert!(animal.contains("next: Flee"), "{animal}");
}
