//! WP26: invite codes through a match service, and seats kept through a restart.

use crate::match_rehearsal::rehearsal;

const CASES: &str = "game::multiplayer::harness::tests::invites::";

fn case(name: &str, witness: &str) {
    rehearsal(&format!("{CASES}{name}"), witness);
}

#[test]
fn host_yields_a_code_and_two_peers_join_by_it() {
    case(
        "host_yields_a_code_and_two_peers_join_by_it",
        "seats [0, 1, 2]; digests agree",
    );
}

#[test]
fn another_build_is_refused_before_a_link_opens() {
    case(
        "another_build_is_refused_before_a_link_opens",
        "Another build was refused by the service before any link",
    );
}

#[test]
fn a_restart_inside_grace_returns_to_the_seat_and_score_and_after_grace_is_a_new_stay() {
    case(
        "a_restart_inside_grace_returns_to_the_seat_and_score_and_after_grace_is_a_new_stay",
        "after grace the restart joined as new stay",
    );
}

#[test]
fn two_seats_refuse_a_third_as_full_and_four_seats_seat_it() {
    case(
        "two_seats_refuse_a_third_as_full_and_four_seats_seat_it",
        "A 2-seat game hosted through the service: third join refused as full",
    );
}

#[test]
fn every_refusal_has_its_own_line_and_unreadable_answers_ask_again() {
    case(
        "every_refusal_has_its_own_line_and_unreadable_answers_ask_again",
        "Join again succeeded once the service answered",
    );
}

#[test]
fn without_a_service_the_game_hosts_and_joins_by_ticket() {
    case(
        "without_a_service_the_game_hosts_and_joins_by_ticket",
        "With no service named the match hosts and joins by ticket",
    );
}

#[test]
fn invite_links_keep_the_page_path_and_without_a_page_the_button_copies_the_code() {
    case(
        "invite_links_keep_the_page_path_and_without_a_page_the_button_copies_the_code",
        "Copy invite code copied",
    );
}

#[test]
fn startup_refuses_a_relative_page_or_one_with_a_fragment() {
    case(
        "startup_refuses_a_relative_page_or_one_with_a_fragment",
        "Startup refused",
    );
}

#[test]
fn the_service_line_reads_codes_words_and_stays() {
    for name in [
        "codes_are_read_from_text_and_links",
        "links_keep_the_page_path_and_none_without_a_page",
        "addresses_must_be_absolute_and_pages_carry_no_fragment",
        "every_word_reads_with_its_status_and_has_its_own_line",
        "a_stay_survives_its_bytes",
    ] {
        rehearsal(&format!("game::multiplayer::service::tests::{name}"), "");
    }
    rehearsal(
        "game::multiplayer::courier::tests::a_post_reads_the_status_and_body_and_a_closed_port_reads_nothing",
        "",
    );
}
