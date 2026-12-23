//! The package's integration tests, one module a file, built into one program. Declare a new test file here.
//! cargo-nextest runs every case in a process of its own, so a file may keep a device, set a static or
//! count GPU objects without disturbing another.

#[cfg(target_os = "macos")]
mod support;
// `proof_gpu`'s valley recorder. `scripts/valley_cost.py` binds a record to this file's path.
#[cfg(target_os = "macos")]
mod valley_cost;

mod bodies_gpu;
mod capabilities_gpu;
mod carriage_gpu;
mod caustic_field_gpu;
mod caustic_night_gpu;
mod caustic_receivers_gpu;
mod channel_gpu;
mod cloud_shade_gpu;
mod clouds_ground_gpu;
mod clouds_sea_gpu;
mod clouds_selection_gpu;
mod controls;
mod current_ladder_gpu;
mod falls_gpu;
mod floating_gpu;
mod flow_bands_gpu;
mod foam_lease_gpu;
mod foam_scene_gpu;
mod frame_contract_gpu;
mod gather_gpu;
mod governor_gpu;
mod held_frames_gpu;
mod inland_floating_gpu;
mod knobs_gpu;
mod lens_admission_gpu;
mod lens_gpu;
mod level_gpu;
mod mirror_capability_gpu;
mod mirror_lookup_gpu;
mod mirror_units_gpu;
mod mirror_views_gpu;
mod optics_once_gpu;
mod plunge_gpu;
mod portable_ground_band_gpu;
mod proof_gpu;
mod puddles_gpu;
mod rain_bands_gpu;
mod rain_capabilities_gpu;
mod rain_controls_gpu;
mod rain_mirror_gpu;
mod rain_selection_gpu;
mod rain_shade_gpu;
mod ray_admission_gpu;
mod ray_instances_gpu;
mod river_caustics_gpu;
mod river_controls_gpu;
mod river_foam_gpu;
mod river_gpu;
mod river_shade_gpu;
mod river_store;
mod scene_gpu;
mod shafts_gpu;
mod stage_gpu;
mod standing_film_gpu;
mod surf_capability_gpu;
mod surf_cut;
mod surf_floating_gpu;
mod surf_frame_gpu;
mod under_frame_gpu;
mod under_light_capability_gpu;
mod under_meter_gpu;
mod under_once_gpu;
mod under_sun_path_gpu;
mod wake_scene_gpu;
mod wet_look_gpu;
mod wet_provider_gpu;
mod wet_shore_gpu;
mod window_grow_gpu;
