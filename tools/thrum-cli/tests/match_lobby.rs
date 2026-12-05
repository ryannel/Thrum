use crate::match_rehearsal::rehearsal;

#[test]
fn ready_and_setup_travel_with_the_match_and_everyone_returns() {
    rehearsal(
        "game::multiplayer::harness::tests::lobby::ready_and_setup_travel_with_the_match_and_everyone_returns",
        "Both ready marks and Map 8 arrived",
    );
}

#[test]
fn continue_selects_the_saved_region_and_refuses_an_outside_selector() {
    rehearsal(
        "game::multiplayer::harness::tests::lobby::continue_selects_the_saved_region_and_refuses_an_outside_selector",
        "Continue selected saved Region B on both worlds",
    );
}

#[test]
fn continue_restores_the_host_checkpoint_in_the_starting_scene() {
    rehearsal(
        "game::multiplayer::harness::tests::lobby::continue_restores_the_host_checkpoint_in_the_starting_scene",
        "Continue restored 23 from the host checkpoint across the table",
    );
}
