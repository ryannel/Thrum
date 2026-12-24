//! The package's integration tests, one module a file, built into one program. Declare a new test file here.
//! cargo-nextest runs every case in a process of its own, so a file may count GPU objects, set a
//! static or lose its device without disturbing another.

// `extract` counts what an extraction allocates on its own thread.
#[global_allocator]
static ALLOCATOR: thrum_test_support::CountingAllocator = thrum_test_support::CountingAllocator;

#[cfg(all(target_os = "macos", feature = "creation-counters"))]
mod ray_shadow_support;
#[cfg(all(target_os = "macos", feature = "creation-counters"))]
mod ray_support;
mod registry_support;
mod support;
mod world_light_fixture;

#[cfg(feature = "creation-counters")]
mod air_state_gpu;
mod atmosphere_stage_table;
mod compile_together;
mod contracts;
mod culling_selection;
mod culling_temporal;
mod device_fault;
mod device_recipe;
mod driven_world_observer;
#[cfg(feature = "creation-counters")]
mod dynamic_scale;
mod edr_transform;
mod effect_state;
mod error_types;
mod extract;
mod far_aerial_gpu;
mod frame_error_kinds;
mod generation_transition;
#[cfg(feature = "creation-counters")]
mod governor_knobs;
mod governor_load;
mod governor_policy;
#[cfg(feature = "creation-counters")]
mod governor_transition;
mod gpu;
mod graph_kinds;
mod haze_scale_gpu;
#[cfg(feature = "creation-counters")]
mod interface_absent;
mod light_records;
mod mesh_stage_request_gpu;
#[cfg(feature = "creation-counters")]
mod metalfx_fallback;
#[cfg(feature = "creation-counters")]
mod metalfx_reset;
mod metallib_keys;
mod metallib_reflection;
mod native_segment;
mod pass_keys;
#[cfg(feature = "creation-counters")]
mod pipeline_archive;
#[cfg(feature = "creation-counters")]
mod prepared_paths;
mod presenter_single_path;
#[cfg(feature = "creation-counters")]
mod ray_ambient_knob_gpu;
#[cfg(feature = "creation-counters")]
mod ray_ambient_only_gpu;
#[cfg(feature = "creation-counters")]
mod ray_governor_gpu;
#[cfg(feature = "creation-counters")]
mod ray_hit_radiance_gpu;
#[cfg(feature = "creation-counters")]
mod ray_hit_radiance_selection_gpu;
mod ray_instances_seam;
mod ray_lamp_shadow_gpu;
#[cfg(feature = "creation-counters")]
mod ray_light_timing_gpu;
#[cfg(feature = "creation-counters")]
mod ray_quality_knobs_gpu;
mod ray_request_gpu;
mod ray_shadow_band_gpu;
mod ray_shadow_cases_gpu;
mod ray_shadow_passes_gpu;
mod ray_shadow_prepared_gpu;
mod ray_shadow_selection_gpu;
#[cfg(feature = "creation-counters")]
mod ray_soft_history_gpu;
#[cfg(feature = "creation-counters")]
mod ray_soft_knob_gpu;
mod ray_structure_absent_gpu;
mod ray_structure_cost_gpu;
mod ray_structure_gpu;
mod ray_structure_lifecycle_gpu;
mod ray_structure_movers_gpu;
mod scene_2d;
mod scene_2d_lifecycle;
mod scene_view_absent_gpu;
mod scene_view_admission;
mod scene_view_air_gpu;
mod scene_view_air_shaded_gpu;
mod scene_view_clip_gpu;
mod scene_view_equal_gpu;
mod scene_view_frame_gpu;
mod scene_view_independent_gpu;
mod scene_view_offscreen_gpu;
mod scene_view_optin_gpu;
mod scene_view_pair_gpu;
mod scene_view_seam;
mod scene_view_shadow_gpu;
mod scene_view_vertical_gpu;
mod sky_overlay_gpu;
mod sprite_band;
mod sprite_blend;
mod sprite_colour;
mod sprite_crisp;
mod sprite_edges;
mod sprite_exact;
mod sprite_order;
mod sprite_rows;
mod surface_fault;
#[cfg(feature = "creation-counters")]
mod timestamp_budget;
mod timing_categories;
mod timing_validity;
mod upload_gpu;
mod visibility;
mod visibility_buckets;
mod wgsl_records;
mod wgsl_single_declaration;
