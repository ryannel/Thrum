use crate::match_rehearsal::rehearsal;

#[test]
fn host_restores_a_near_limit_save_while_commands_and_peers_play() {
    rehearsal(
        "game::multiplayer::harness::tests::restores::the_host_transfers_a_near_limit_save_through_live_ticks",
        "Near-limit checkpoint",
    );
}

#[test]
fn guest_cannot_save_or_restore_the_hosts_slot() {
    rehearsal(
        "game::multiplayer::tests::saves::repairs_do_not_give_a_guest_the_hosts_saves_or_let_its_screen_restore",
        "Guest save and restore refused",
    );
}

#[test]
fn windowless_host_holds_its_checkpoint_until_start_or_continue() {
    rehearsal(
        "game::multiplayer::harness::tests::a_windowless_startup_checkpoint_belongs_to_the_world_not_the_first_guest",
        "The windowless checkpoint was in neither guest's local slot",
    );
}

#[test]
fn windowless_screen_cannot_save_but_a_rule_can() {
    rehearsal(
        "game::multiplayer::tests::saves::a_windowless_host_has_no_solo_seat_but_rules_can_write_its_slot",
        "Windowless screen restore refused",
    );
}
