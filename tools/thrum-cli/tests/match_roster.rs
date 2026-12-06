use crate::match_rehearsal::rehearsal;

#[test]
fn full_match_refusal_and_token_rejoin() {
    rehearsal(
        "game::multiplayer::harness::tests::public_match_join_reports_full_and_token_resumes_the_same_stay",
        "Full refused in SESSION, TestMatch and the lobby while here and away",
    );
}

#[test]
fn person_replaces_a_bot_on_the_host_replica_and_replay() {
    rehearsal(
        "game::multiplayer::tests::seats::a_person_replaces_the_lowest_bot_on_the_host_replica_and_replay",
        "seat 1 changed from Player",
    );
}

#[test]
fn edits_take_effect_at_one_tick_across_a_delayed_table() {
    rehearsal(
        "game::multiplayer::harness::tests::table_edits_share_one_boundary_with_a_delayed_peer",
        "Table edits shared tick",
    );
}
