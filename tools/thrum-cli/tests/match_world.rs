use std::{path::Path, process::Command};

use crate::match_rehearsal::rehearsal;

#[test]
fn multiplayer_is_absent_from_the_solo_dependency_graph() {
    if std::env::var("THRUM_SDK_MATCH_FEATURE_GRAPH").as_deref() == Ok("verified") {
        return;
    }
    let status = Command::new("python3")
        .arg(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/build_sdk_match_dev_fixture.py"))
        .arg("--graph-only")
        .status()
        .expect("query SDK dependency graph");
    assert!(status.success());
}

#[test]
fn the_baseline_carries_level_collision_and_tile_appearance() {
    rehearsal(
        "game::multiplayer::tests::baseline::the_baseline_is_atomic_and_restores_the_wall_offer_roster_and_digest",
        "Restored wall hit and snow/wall submission",
    );
}

#[test]
fn the_public_rehearsal_guest_hits_the_wall_and_draws_the_selected_tile() {
    rehearsal(
        "game::multiplayer::tests::baseline::a_test_match_late_join_steers_into_the_host_wall_and_draws_the_selected_tile",
        "TestMatch guest stopped at",
    );
}

#[test]
fn a_late_join_installs_the_current_world_and_repairs_divergence() {
    rehearsal(
        "game::multiplayer::tests::baseline::a_real_session_late_join_installs_the_sdk_world_and_repairs_divergence",
        "Late join installed two heroes and repaired divergence at confirmed tick",
    );
}

#[test]
fn a_different_rule_set_is_refused_before_play() {
    rehearsal(
        "game::multiplayer::tests::baseline::the_session_refuses_a_different_identity_before_installing_a_baseline",
        "SESSION refused the same callback at a different cadence before play",
    );
}

#[test]
fn a_different_effective_rule_phase_is_refused_before_play() {
    rehearsal(
        "game::multiplayer::tests::baseline::hello_compares_effective_rule_phases",
        "SESSION refused the same callback in a different phase before play",
    );
}

#[test]
fn a_different_tileset_gameplay_recipe_is_refused_before_play() {
    rehearsal(
        "game::multiplayer::tests::baseline::hello_compares_the_tilesets_gameplay_glyph_recipe",
        "SESSION refused absent collision, one-way, layer, tile size and mark changes before play",
    );
}

#[test]
fn different_scene_rules_are_refused_before_play() {
    rehearsal(
        "game::multiplayer::tests::baseline::hello_compares_scene_rules_outside_the_main_callback_list",
        "SESSION refused away behavior, level capacity, spawn order, scene requests and space changes before play",
    );
}

#[test]
fn different_prefab_recipes_are_refused_before_play() {
    rehearsal(
        "game::multiplayer::tests::catalog_identity::hello_compares_resolved_prefab_defaults_and_children",
        "Hello refused different inherited prefab defaults, child defaults and part names before play",
    );
}

#[test]
fn different_content_catalogs_are_refused_before_play() {
    rehearsal(
        "game::multiplayer::tests::catalog_identity::hello_compares_registered_catalogs_and_loaded_record_bytes",
        "Hello refused different content selections and selected record bytes before play",
    );
}

#[test]
fn gameplay_traffic_does_not_scale_with_crowd_size() {
    rehearsal(
        "game::multiplayer::tests::baseline::post_baseline_traffic_does_not_scale_with_700_extra_enemies",
        "Gameplay traffic for 0 and 700 enemies",
    );
}

#[test]
fn factories_do_not_share_frame_callbacks_between_worlds() {
    rehearsal(
        "game::multiplayer::harness::tests::host_and_guest_register_independent_frame_callbacks",
        "Host and peer frame callbacks retain independent captured state",
    );
}

#[test]
fn a_shared_fixture_does_not_mask_changed_file_content() {
    rehearsal(
        "game::multiplayer::tests::catalog_identity::a_shared_fixture_does_not_replace_each_ends_file_catalog",
        "Hello refused changed file-backed health despite the shared fixture",
    );
}

#[test]
fn a_missing_lobby_setup_decoder_is_refused_before_play() {
    rehearsal(
        "game::multiplayer::harness::tests::lobby::hello_requires_the_lobby_setup_decoder_not_just_the_resource",
        "Hello refused incompatible setup decoders before play",
    );
}

#[test]
fn matching_simulation_builds_keep_confirming_ticks() {
    rehearsal(
        "game::multiplayer::tests::build_identity::the_collision_build_is_part_of_negotiation",
        "Matching simulation build advanced",
    );
}

#[test]
fn incompatible_save_decoders_and_capture_columns_are_refused_before_play() {
    rehearsal(
        "game::multiplayer::tests::catalog_identity::hello_compares_save_decoders_captures_and_compiled_columns",
        "Hello refused missing, reordered, conditional and extra-column save decoders before play",
    );
}
