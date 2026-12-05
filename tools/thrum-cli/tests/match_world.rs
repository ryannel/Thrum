use std::{path::Path, process::Command};

use crate::match_rehearsal::rehearsal;

#[test]
fn multiplayer_is_absent_from_the_solo_dependency_graph() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let sdk = include_str!("../support/sdk-package.txt").trim();
    for multiplayer in [false, true] {
        let mut cargo = Command::new(std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into()));
        cargo.current_dir(&root).args([
            "tree",
            "--locked",
            "--offline",
            "-p",
            sdk,
            "--no-default-features",
            "-e",
            "normal",
        ]);
        if multiplayer {
            cargo.args(["--features", "multiplayer"]);
        }
        let output = cargo.output().expect("query SDK dependency graph");
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        let tree = String::from_utf8(output.stdout).unwrap();
        for dependency in ["thrum-transport", "thrum-network"] {
            assert_eq!(tree.contains(dependency), multiplayer, "{tree}");
        }
    }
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
        "SESSION refused the different rule-set before play",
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
