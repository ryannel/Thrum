@group(1) @binding(24) var<uniform> ambient_frame: AmbientFrame;
@group(1) @binding(25) var ambient_history: texture_2d<f32>;

fn ambient_contact(input: VertexOutput) -> f32 {
    if ambient_frame.valid == 0u || input.history_valid == 0u { return 1.0; }
    let previous = input.current_clip + input.clip_delta;
    if previous.w <= 0.0 { return 1.0; }
    let screen = ambient_previous_pixel(input.position.xy, motion_vector(input), ambient_frame);
    let stride = f32(ambient_frame.stride);
    let offset = f32(ambient_frame.stride / 2u) + 0.5;
    let position = (screen - offset) / stride;
    let first = vec2<i32>(floor(position));
    let alpha = fract(position);
    let z = previous.z / previous.w;
    let extent = (ambient_frame.written_extent + ambient_frame.stride - 1u) / ambient_frame.stride;
    var sum = 0.0;
    var weight_sum = 0.0;
    for (var y = 0; y <= 1; y++) {
        for (var x = 0; x <= 1; x++) {
            let at = first + vec2(x, y);
            if !ambient_in_bounds(at, extent) { continue; }
            let sample = textureLoad(ambient_history, at, 0).xy;
            let spatial = mix(1.0 - alpha, alpha, vec2<f32>(f32(x), f32(y)));
            let weight = spatial.x * spatial.y * ambient_depth_weight(sample.y, z);
            sum += weight * sample.x;
            weight_sum += weight;
        }
    }
    if weight_sum > 1e-4 { return clamp(sum / weight_sum, 0.0, 1.0); }
    // Screen-space occlusion keeps its retained behaviour: a pixel with no tap on its surface is open.
    if !AMBIENT_TRACED { return 1.0; }
    // No bilinear tap lies on this surface. That happens along silhouettes and
    // contacts at a reduced extent, where the nearest samples are the occluder's.
    // Take the closest-depth tap of the 4x4 neighbourhood instead of reporting
    // the surface unoccluded, which lit it as single bright pixels.
    var best = 1.0;
    var best_error = 0.05;
    for (var y = -1; y <= 2; y++) {
        for (var x = -1; x <= 2; x++) {
            let at = first + vec2(x, y);
            if !ambient_in_bounds(at, extent) { continue; }
            let sample = textureLoad(ambient_history, at, 0).xy;
            if sample.y <= 0.0 || z <= 0.0 { continue; }
            let error = abs(sample.y - z) / z;
            if error < best_error {
                best_error = error;
                best = clamp(sample.x, 0.0, 1.0);
            }
        }
    }
    return best;
}
