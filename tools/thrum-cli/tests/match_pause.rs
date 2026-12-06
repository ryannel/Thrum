use crate::match_rehearsal::rehearsal;

#[test]
fn late_and_neutral_frames_preserve_one_press() {
    rehearsal(
        "game::multiplayer::harness::tests::a_late_press_and_one_across_neutral_are_each_admitted_once",
        "Late frame and neutral gap each delivered one press",
    );
}

#[test]
fn a_pause_discards_its_tap_through_a_link_gap() {
    rehearsal(
        "game::multiplayer::harness::tests::dropped_frames_through_unpause_do_not_revive_a_paused_press",
        "Five presses before pause, five through the dropped frames, six after the next press",
    );
}

#[test]
fn replay_and_live_admission_have_the_same_rule_effects() {
    rehearsal(
        "game::multiplayer::tests::pause::a_marked_command_run_replays_solo_and_matches_live_play_after_empty_paused_ticks",
        "solo and replay agree at all six endpoints",
    );
}

#[test]
fn a_queued_command_is_read_once_without_a_burst() {
    rehearsal(
        "game::multiplayer::tests::pause::a_guest_pause_preserves_the_clock_and_reads_the_queued_command_once_after_resume",
        "guest paused at",
    );
}
