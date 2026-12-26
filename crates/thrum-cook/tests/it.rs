//! The package's integration tests, one module a file, built into one program. Declare a new test file here.

#![expect(
    clippy::disallowed_methods,
    reason = "a failed test names its own line"
)]

mod font_support;
mod sheet_support;

mod breakable;
mod breakable_absent;
mod cook_loop;
mod decode_once;
mod edit_to_visible;
mod face_cook;
mod hostile_products;
mod leg_geometry;
mod lightmap_absent;
mod lightmap_layout;
mod locomotion_rig;
mod locomotion_set;
mod look_chain;
mod model_materials;
mod music_layers;
mod music_layers_hostile;
mod music_plays_once;
mod native_rig;
mod nav_cook;
mod pose_numbers;
mod pose_texture;
mod preview_saves;
mod ragdoll_rig;
mod release_folder;
mod rig_activities;
mod serve_and_watch;
mod sheet_groups;
mod sound_codec;
mod sound_hostile;
mod sound_source;
mod sound_store;
mod sound_support;
mod stand_in;

mod error_types;
mod font_cook;
mod font_hostile;
mod forest_skin;
mod sheet_cook;
mod sheet_hostile;
