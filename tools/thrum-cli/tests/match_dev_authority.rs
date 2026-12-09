use crate::match_rehearsal::rehearsal;

#[test]
fn host_and_guest_authority_and_recording_replay() {
    rehearsal(
        "game::multiplayer::tests::dev_authority::host_and_guest_authority_and_recording_replay",
        "authority_and_recording_verified",
    );
}

#[test]
fn local_setting_stays_on_peer_screen_and_persists_without_stepping() {
    rehearsal(
        "game::multiplayer::tests::dev_authority::local_setting_changes_peer_screen_and_persists_without_stepping_or_recording",
        "local_setting_verified",
    );
}

#[test]
fn windowless_match_lowest_seat_shared_settings_and_no_dev_edits() {
    rehearsal(
        "game::multiplayer::tests::dev_authority::windowless_match_admits_lowest_seat_shared_setting_and_refuses_others_and_dev_edits",
        "windowless_match_authority_verified",
    );
}

#[test]
fn multiple_host_dev_edits_and_commit_time_refusal() {
    rehearsal(
        "game::multiplayer::tests::dev_authority::multiple_host_dev_edits_and_commit_time_refusal_are_not_dropped",
        "multi_edit_batch_verified",
    );
}

#[test]
fn delayed_windowless_shared_settings_reply_only_after_own_commit() {
    rehearsal(
        "game::multiplayer::tests::dev_authority::delayed_windowless_shared_settings_reply_only_after_own_commit",
        "delayed_replies_correlated_verified",
    );
}

#[test]
fn host_setting_burst_and_guest_screen_panel() {
    rehearsal(
        "game::multiplayer::tests::dev_authority::host_setting_burst_respects_action_limit_and_guest_screen_panel_ignores_shared_edit",
        "burst_and_guest_panel_verified",
    );
}
