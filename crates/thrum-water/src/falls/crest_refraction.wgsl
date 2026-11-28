@group(1) @binding(3) var crest_radiance: texture_2d<f32>;
@group(1) @binding(4) var crest_distance: texture_2d<f32>;

fn crest_transmission(point: vec3<f32>, look: vec3<f32>, normal: vec3<f32>,
    opening: f32) -> vec4<f32> {
    // Perturb a short path through the curved lip and read the rock from
    // the same scene gather the pool already samples.
    let bend = refract(-look, normal, 1.0 / 1.333) + look;
    let clip = view.view_proj * vec4(point + mix(0.10, 0.25, opening) * bend, 1.0);
    if clip.w <= 0.0 { return vec4(0.0); }
    let uv = 0.5 + clip.xy / clip.w * vec2(0.5, -0.5);
    if any(uv < vec2(0.0)) || any(uv >= vec2(1.0)) { return vec4(0.0); }
    let pixel = vec2<u32>(uv * view_aux.viewport_inv_viewport.xy);
    if any(pixel < optics.dispatch.xy) || any(pixel >= optics.dispatch.xy + optics.dispatch.zw)
        || !optics_source(pixel) { return vec4(0.0); }
    let depth = textureLoad(crest_distance, pixel, 0).x;
    let travel = length(point - view.camera_xyz_time.xyz);
    let behind = smoothstep(travel - 0.05, travel + 0.02, depth);
    let nearby = 1.0 - smoothstep(travel + 0.6, travel + 1.4, depth);
    let confidence = behind * nearby;
    if confidence <= 0.0 { return vec4(0.0); }
    let light = textureLoad(crest_radiance, pixel, 0).rgb / environment_storage_scale();
    return vec4(light, confidence);
}
