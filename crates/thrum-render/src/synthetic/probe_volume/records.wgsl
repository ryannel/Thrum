// Shared GPU-bound records for the probe volume (single declaration).

struct ProbeCascade {
    origin_cell: vec3<i32>,
    spacing: f32,
    prev_origin_cell: vec3<i32>,
    reset: u32,
}

struct ProbeVolumeConfig {
    cascades: array<ProbeCascade, 4>,
    // [dim_x, dim_y, dim_z, frame_index]
    dims_frame: vec4<u32>,
    // [rays_per_probe, update_stride, probes_per_frame, reset_all]
    schedule: vec4<u32>,
    // [fill_alpha, normal_bias_scale, max_ray_reach, hysteresis]
    params: vec4<f32>,
    ray_rot_x: vec4<f32>,
    ray_rot_y: vec4<f32>,
    ray_rot_z: vec4<f32>,
}

struct ProbeState {
    offset: vec3<f32>,
    state: u32,
}
