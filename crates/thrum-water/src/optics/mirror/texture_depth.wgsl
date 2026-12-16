@group(3) @binding(43) var mirror_depth_map: texture_2d_array<f32>;

fn mirror_light(
    slot: i32, surface: vec3<f32>, surface_normal: vec3<f32>, moments: vec3<f32>, depth: f32,
    minimum_band_lod: f32,
) -> vec4<f32> {
    return mirror_light_from(mirror_depth_map,slot,surface,surface_normal,moments,depth,minimum_band_lod);
}
