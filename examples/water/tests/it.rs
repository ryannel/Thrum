//! The package's integration tests, one module a file, built into one test binary (GATE-TIME
//! mechanism 10). A new test file is declared here; a file runs as a target of its own only while
//! something names its binary or it has to run apart, as `[[test]]` in Cargo.toml says.

#[cfg(target_os = "macos")]
mod support;

mod caustic_night_gpu;
mod foam_lease_gpu;
mod frame_contract_gpu;
mod inland_floating_gpu;
mod lens_admission_gpu;
mod level_gpu;
mod portable_ground_band_gpu;
mod scene_gpu;
mod wake_scene_gpu;
mod window_grow_gpu;

mod surf_cut;

mod held_frames_gpu;
mod ray_admission_gpu;
mod ray_instances_gpu;
mod river_shade_gpu;
