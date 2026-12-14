//! The package's integration tests, one module a file, built into one test binary (GATE-TIME
//! mechanism 10). A new test file is declared here; a file runs as a target of its own only while
//! something names its binary or it has to run apart, as `[[test]]` in Cargo.toml says.
#![cfg(feature = "proving")]

pub mod support;

mod capture_display_phase_gpu;
mod clouds_display_phase_gpu;
mod clouds_frame_contract_gpu;
mod clouds_shade_gpu;
mod clouds_weather_gpu;
mod cooked_material_gpu;
mod cooked_rows_gpu;
mod effect_after_opaque_gpu;
mod effect_cadence_gpu;
mod effect_display_phase_gpu;
mod effect_resume_gpu;
mod effect_state_gpu;
mod exit_scene_gpu;
mod forest_rain_commit;
mod host_gpu;
mod lent_products_gpu;
mod nav_valley;
mod nav_valley_links;
mod nav_valley_routes;
mod npc_valley;
mod sprite_launch;
mod sprite_scene_3d_control;
mod surface_gpu;
mod temporal_volume_gpu;
mod terrain_bank;
mod vegetation_canopy;
