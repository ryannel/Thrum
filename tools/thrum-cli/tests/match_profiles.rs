use crate::match_rehearsal::rehearsal;

#[test]
fn the_profile_lands_before_player_joined_through_a_datagram_gap() {
    rehearsal(
        "game::multiplayer::harness::tests::profiles::the_profile_lands_before_join_with_or_without_a_datagram_gap",
        "Profile of 12334 bytes was read by PlayerJoined with datagram gap=true",
    );
}

#[test]
fn slots_follow_the_stay_and_a_refused_value_defaults() {
    rehearsal(
        "game::multiplayer::harness::tests::profiles::confirmed_progress_is_written_for_its_stay_and_invalid_profiles_default",
        "Returning stay received 19, new stay brought 19 instead of 23",
    );
}
