//! The package's integration tests, one module a file, built into one program. Declare a new test file here.
//! cargo-nextest runs every case in a process of its own, so a file may keep a device, set a static or
//! count GPU objects without disturbing another.

// `simulation` and `frame_alloc` count what a tick or a frame allocates on its own thread.
#[global_allocator]
static ALLOCATOR: thrum_test_support::CountingAllocator = thrum_test_support::CountingAllocator;

mod exit_scene;
mod game_alone;
mod routes;
mod simulation;

#[cfg(feature = "proving")]
mod cloud_library_authoring;
#[cfg(feature = "proving")]
mod font_gpu_fixture;
#[cfg(feature = "proving")]
mod placed;
#[cfg(feature = "proving")]
mod rain_support;
#[cfg(feature = "proving")]
mod sprite_sheet_fixture;
#[cfg(feature = "proving")]
mod status_metal;
#[cfg(feature = "proving")]
mod status_store;
#[cfg(feature = "proving")]
mod support;
#[cfg(feature = "proving")]
mod valley_route_support;
#[cfg(feature = "proving")]
mod view_volume;

#[cfg(feature = "proving")]
mod capture_display_phase_gpu;
#[cfg(feature = "proving")]
mod clouds_clear_gpu;
#[cfg(feature = "proving")]
mod clouds_controls;
#[cfg(feature = "proving")]
mod clouds_display_phase_gpu;
#[cfg(feature = "proving")]
mod clouds_frame_contract_gpu;
#[cfg(feature = "proving")]
mod clouds_ground_selection_gpu;
#[cfg(feature = "proving")]
mod clouds_library;
#[cfg(feature = "proving")]
mod clouds_meter_gpu;
#[cfg(feature = "proving")]
mod clouds_selection_gpu;
#[cfg(feature = "proving")]
mod clouds_shade_gpu;
#[cfg(feature = "proving")]
mod clouds_weather_gpu;
#[cfg(feature = "proving")]
mod cooked_assets_gpu;
#[cfg(feature = "proving")]
mod cooked_material_gpu;
#[cfg(feature = "proving")]
mod cooked_rows_gpu;
#[cfg(feature = "proving")]
mod effect_after_opaque_gpu;
#[cfg(feature = "proving")]
mod effect_cadence_gpu;
#[cfg(feature = "proving")]
mod effect_display_phase_gpu;
#[cfg(feature = "proving")]
mod effect_resume_gpu;
#[cfg(feature = "proving")]
mod effect_state_gpu;
#[cfg(feature = "proving")]
mod exit_scene_gpu;
#[cfg(feature = "proving")]
mod field_occlusion_gpu;
#[cfg(feature = "proving")]
mod forest_rain_commit;
#[cfg(feature = "proving")]
mod frame_alloc;
#[cfg(feature = "proving")]
mod host_gpu;
#[cfg(feature = "proving")]
mod interface_status_gpu;
#[cfg(feature = "proving")]
mod interface_status_sweep;
#[cfg(feature = "proving")]
mod interface_status_switch;
#[cfg(feature = "proving")]
mod interface_text_gpu;
#[cfg(feature = "proving")]
mod interface_valley;
#[cfg(feature = "proving")]
mod lent_products_gpu;
#[cfg(feature = "proving")]
mod mesh_stage_gpu;
#[cfg(feature = "proving")]
mod nav_valley;
#[cfg(feature = "proving")]
mod nav_valley_links;
#[cfg(feature = "proving")]
mod nav_valley_routes;
#[cfg(feature = "proving")]
mod npc_valley;
#[cfg(feature = "proving")]
mod rain_selection_gpu;
#[cfg(feature = "proving")]
mod rain_valley_gpu;
#[cfg(feature = "draw-probe")]
mod ray_tracing;
#[cfg(feature = "proving")]
mod sprite_launch;
#[cfg(feature = "proving")]
mod sprite_scene_3d_control;
#[cfg(feature = "proving")]
mod sprite_sheets_gpu;
#[cfg(feature = "proving")]
mod surface_gpu;
#[cfg(feature = "proving")]
mod temporal_volume_gpu;
#[cfg(feature = "proving")]
mod terrain_bank;
#[cfg(feature = "proving")]
mod valley_culling_gpu;
#[cfg(feature = "proving")]
mod vegetation_canopy;
#[cfg(feature = "proving")]
mod wet_provider_gpu;
