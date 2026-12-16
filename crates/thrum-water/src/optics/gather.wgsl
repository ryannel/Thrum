@group(1) @binding(0) var opaque_depth: texture_depth_2d;
@group(1) @binding(2) var opaque_colour: texture_2d<f32>;
@group(1) @binding(3) var captured_radiance: texture_storage_2d<rgba16float, write>;
@group(1) @binding(4) var captured_distance: texture_storage_2d<r32float, write>;

struct OpaqueRay {
    pixel: vec2<u32>,
    depth: f32,
    world: vec3<f32>,
    distance: f32,
}

fn opaque_ray(pixel: vec2<u32>) -> OpaqueRay {
    let depth = textureLoad(opaque_depth, pixel, 0);
    var result = OpaqueRay(pixel, depth, vec3(0.0), 0.0);
    if depth > 0.0 {
        let homogeneous = optics_unproject(optics_uv(pixel), depth);
        let world = homogeneous.xyz / homogeneous.w;
        let path = length(world - view.camera_xyz_time.xyz);
        if path <= 4000.0 {
            result.world = world;
            result.distance = path;
        }
    }
    // Both targets already reserve the full extent. Keep distance on the
    // opaque pixel lattice even when we shade a quarter as many colours.
    textureStore(captured_distance, pixel, vec4(result.distance, 0.0, 0.0, 0.0));
    return result;
}

fn gathered_block(texel: vec2<u32>) -> OpaqueRay {
    var selected: OpaqueRay;
    let base = texel * 2u;
    for (var lane = 0u; lane < 4u; lane++) {
        let pixel = base + vec2(lane & 1u, lane >> 1u);
        if any(pixel >= optics_extent()) || !optics_source(pixel) { continue; }
        let ray = opaque_ray(pixel);
        // Prefer the farther side of a silhouette. Reverse-Z orders plane
        // depths independently of the four view directions. Skip sky.
        if ray.distance > 0.0 && (selected.distance == 0.0 || ray.depth < selected.depth) {
            selected = ray;
        }
    }
    return selected;
}

fn capture_water(id: vec2<u32>, falls: bool) {
    if any(id >= optics.dispatch.zw) { return; }
    let texel = optics.dispatch.xy + id;
    var ray: OpaqueRay;
    if optics.trace_budget.y == 1u {
        if !optics_source(texel) { return; }
        ray = opaque_ray(texel);
    } else {
        ray = gathered_block(texel);
    }
    var radiance = vec3(0.0);
    var fall = 0.0;
    if ray.distance > 0.0 || (falls && optics.trace_budget.y == 1u) {
        let colour = textureLoad(opaque_colour, ray.pixel, 0);
        if falls { record_fall_gather(ray.pixel, colour, ray.depth); }
        if ray.distance > 0.0 {
            let air = environment_aerial(ray.world, optics_uv(ray.pixel));
            let scale = environment_storage_scale();
            radiance = max(colour.rgb - air.scatter * scale, vec3(0.0)) /
                max(air.transmission, vec3(0.001));
            if falls { fall = 1.0 - colour.a; }
        }
    }
    textureStore(captured_radiance, texel, vec4(min(radiance, vec3(65504.0)), fall));
}

@compute @workgroup_size(8, 8)
fn gather(@builtin(global_invocation_id) id: vec3<u32>) {
    capture_water(id.xy, false);
}
