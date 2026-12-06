use crate::match_rehearsal::rehearsal;

#[test]
fn a_delayed_guest_shows_a_hop_then_eases_height_and_turn() {
    rehearsal(
        "game::multiplayer::harness::tests::hop::the_delayed_guests_hop_is_shown_before_confirmation_and_eases_correction",
        "Midair easing",
    );
}

#[test]
fn a_late_join_reads_the_confirmed_height_and_rotation() {
    rehearsal(
        "game::multiplayer::harness::tests::hop::the_late_join_baseline_carries_the_confirmed_hops_height_and_turn",
        "Landed with equal Transform3d and digest",
    );
}

#[test]
fn the_turn_wrap_uses_the_shorter_arc() {
    rehearsal(
        "game::multiplayer::prediction::presentation::tests::easing_crosses_the_short_arc_at_the_turn_wrap",
        "easing_crosses_the_short_arc_at_the_turn_wrap ... ok",
    );
}
