@group(2) @binding(26) var lens_coverage_output: texture_storage_2d_array<r32float, write>;
@group(1) @binding(0) var lens_opaque_depth: texture_depth_2d;

@compute @workgroup_size(8, 8)
fn resolve_lens_coverage(@builtin(global_invocation_id) pixel: vec3<u32>) {
    if any(pixel.xy >= lens_history.frame.extent) { return; }
    if USE_LENS_CEILING && lens_faces.may_be_wet == 0u && lens_faces.count <= arrayLength(&lens_faces.faces) {
        textureStore(lens_coverage_output, vec2<i32>(pixel.xy), i32(lens_history.frame.state.x),
            vec4(-1.0, 0.0, 0.0, 0.0));
        return;
    }
    let lens = trace_lens(optics_uv(pixel.xy));
    textureStore(lens_coverage_output, vec2<i32>(pixel.xy), i32(lens_history.frame.state.x),
        vec4(lens.signed_depth, 0.0, 0.0, 0.0));
}

fn read_lens(pixel: vec2<u32>) -> LensPoint {
    let point = lens_point(optics_uv(pixel));
    if lens_history.frame.state.y == 0u { return LensPoint(point, point.y - 1.0, -1.0); }
    let depth = textureLoad(lens_coverage_image, vec2<i32>(pixel), i32(lens_history.frame.state.x), 0).x;
    return LensPoint(point, point.y + depth, depth);
}

fn previous_lens_clip(world: vec3<f32>) -> vec3<f32> {
    return (lens_history.frame.before_projection * vec4(world, 1.0)).xyw;
}

// A point outside the prior view has no old optical path to reject.
fn switched_lens_medium(pixel: vec2<u32>, before: vec3<f32>) -> bool {
    if lens_history.frame.state.w == 0u || before.z <= 0.0 { return false; }
    let uv = before.xy / before.z * vec2(0.5, -0.5) + 0.5;
    if any(uv < vec2(0.0)) || any(uv >= vec2(1.0)) { return false; }
    let wet = water_at_lens(vec2<i32>(pixel));
    var was_wet = false;
    if lens_history.frame.state.z != 0u {
        let old_pixel = vec2<i32>(uv * vec2<f32>(lens_history.frame.before_extent));
        was_wet = textureLoad(lens_coverage_image, old_pixel, i32(1u - lens_history.frame.state.x), 0).x > 0.0;
    }
    return wet != was_wet;
}

@fragment fn lens_medium_fragment(@builtin(position) clip: vec4<f32>) -> Output {
    let pixel = vec2<u32>(clip.xy);
    let depth = textureLoad(lens_opaque_depth, vec2<i32>(pixel), 0);
    let point = optics_unproject(optics_uv(pixel), depth);
    var before = lens_history.frame.before_projection * point;
    if depth == 0.0 {
        let ray = point.xyz - view.camera_xyz_time.xyz * point.w;
        before = lens_history.frame.before_projection * vec4(ray, 0.0);
    } else {
        let world = point.xyz / point.w;
        for (var index = 0u; index < lens_history.frame.hull_count.x; index++) {
            let hull = lens_history.frame.hulls[index];
            if all(world >= hull.low.xyz) && all(world <= hull.high.xyz) {
                before = lens_history.frame.before_projection * (hull.before_from_world * vec4(world, 1.0));
                break;
            }
        }
    }
    if !switched_lens_medium(pixel, before.xyw) { discard; }
    return Output(vec4(0.0), vec2(0.0), 1.0);
}

// An admitted lens can be entirely dry or straddle the water. Use the
// submitted near-plane cut for the actual ray, including live wakes.
fn river_submerged(pixel:vec2<i32>)->bool {
    return water_at_lens(pixel);
}
