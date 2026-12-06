use crate::match_rehearsal::rehearsal;

#[test]
fn the_controller_uses_host_clocks_and_replays_held_frames_and_read_state() {
    rehearsal(
        "game::multiplayer::harness::tests::prediction::late_join_uses_host_clocks_and_corrects_held_input_resource_and_same_phase",
        "Stationary same phase correction",
    );
}

#[test]
fn speculative_and_newly_confirmed_dust_reach_each_screen_once() {
    rehearsal(
        "game::multiplayer::harness::tests::prediction::two_players_predict_own_dust_and_only_unseen_emissions_confirm",
        "unseen ordinals and the other player's dust",
    );
}

#[test]
fn query_requires_explicit_opt_out_at_match_startup() {
    rehearsal(
        "game::multiplayer::tests::multiplayer_admission_requires_explicit_opt_out_for_queries_and_event_reads",
        "Query",
    );
}
