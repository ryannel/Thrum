//! Windowless examples and regression checks for the game SDK.

use std::process::{Command, Output};

mod aim;
mod arrivals;
mod attached;
mod attached3d;
mod bodies2d;
#[cfg(feature = "multiplayer")]
mod bodies2d_match;
mod bodies3d;
#[cfg(feature = "multiplayer")]
mod bodies3d_match;
mod bundles;
mod camera_follow;
mod camera_rig;
mod camera_zoom;
mod cars3d;
mod doors3d;
#[cfg(feature = "multiplayer")]
mod doors3d_match;
mod draw3d;
mod draw_shapes;
#[cfg(all(feature = "dev", feature = "play"))]
mod engine_shaders;
mod feature_closure;
mod first_person;
mod footing;
#[cfg(feature = "dev")]
mod frame_costs;
mod frame_events;
mod frame_state;
mod held_answers;
#[cfg(feature = "multiplayer")]
mod hit_stop;
mod input;
mod joints3d;
mod lights;
mod lights3d;
#[cfg(feature = "sound")]
mod listen;
#[cfg(feature = "multiplayer")]
mod match3d;
mod menu_requests;
mod mistakes;
mod mistakes_input;
mod modal_input;
mod numbers;
mod offer_answers;
mod offer_hands;
mod pad_input;
mod particle_effects;
#[cfg(feature = "multiplayer")]
mod pause_holds;
mod pause_menu;
mod queued_offers;
mod ragdolls3d;
mod replay;
mod rules;
mod scenery3d;
mod scenes;
mod scenes3d;
mod screen_actions;
mod screen_commands;
mod screen_input;
#[cfg(feature = "dev")]
mod screen_link;
mod screen_numbers;
mod senses3d;
mod settings_panel;
mod shader_values;
mod solo_pause;
#[cfg(feature = "sound")]
mod sound3d;
mod sound_mix;
mod space;
mod space3d;
mod sprite_looks;
mod sweeps;
mod taken_view;
mod test_screen;
mod ui_style;
mod whole_game_recordings;
mod worked_examples;
mod written_wrong;

mod family;
mod family_overlap;
mod mistakes_prefabs;
mod ownership;
mod prefabs;
mod support;

mod capacity;
mod carried_rider;
mod content_fields;
mod followed_moves;
mod level3d;
mod level_contacts;
mod level_content;
mod level_depth;
mod level_identity;
mod level_pieces;
mod move2d;
mod move3d;
mod one_way_platform;
mod outside_rules;
mod placed_glyphs;
mod plants3d;
mod refused_glyph;
mod tiled_geometry;
mod water3d;

/// Plays a game of `test-fixtures/`, which declares prefabs and so has a program apart from the tests.
fn fixture(game: &str, args: &[&str]) -> Output {
    let output = Command::new(env!("CARGO_BIN_EXE_sdk-fixtures"))
        .arg(game)
        .args(args)
        .output()
        .expect("run the Cargo-built game fixture");
    assert!(
        output.status.success(),
        "{game} {args:?} exited with {}\n{}\n{}",
        output.status,
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    output
}
mod recorded_ticks;
mod save_capture;
mod save_kept;
mod save_level;
mod save_profile;
mod save_restore;
mod together;
mod touch_controls;
mod unheard_names;
mod used_by_nothing;
mod walkers3d;
mod zoom;

mod demo_traps;
#[cfg(feature = "dev")]
mod faults;
#[cfg(all(feature = "dev", feature = "ui"))]
mod input_trace_routing;
mod input_trace_rules;
