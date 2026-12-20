// LIGHTING WP1: the light step reads the last gather's bounce by reprojection,
// checked against depth, exactly as it reads occlusion. After a camera cut or
// a reset it reads no earlier frame and the bounce is zero.
@group(1) @binding(33) var<uniform> bounce_frame: AmbientFrame;
@group(1) @binding(34) var bounce_history: texture_2d<f32>;

fn screen_bounce(input: VertexOutput) -> vec3<f32> {
    if bounce_frame.valid == 0u || input.history_valid == 0u { return vec3(0.0); }
    let previous = input.current_clip + input.clip_delta;
    if previous.w <= 0.0 { return vec3(0.0); }
    let screen = ambient_previous_pixel(input.position.xy, motion_vector(input), bounce_frame);
    let stride = f32(bounce_frame.stride);
    let offset = f32(bounce_frame.stride / 2u) + 0.5;
    let position = (screen - offset) / stride;
    let first = vec2<i32>(floor(position));
    let alpha = fract(position);
    let z = previous.z / previous.w;
    let extent = (bounce_frame.written_extent + bounce_frame.stride - 1u) / bounce_frame.stride;
    var sum = vec3(0.0);
    var weight_sum = 0.0;
    for (var y = 0; y <= 1; y++) {
        for (var x = 0; x <= 1; x++) {
            let at = first + vec2(x, y);
            if !ambient_in_bounds(at, extent) { continue; }
            let sample = textureLoad(bounce_history, at, 0);
            let spatial = mix(1.0 - alpha, alpha, vec2<f32>(f32(x), f32(y)));
            let weight = spatial.x * spatial.y * ambient_depth_weight(sample.w, z);
            sum += weight * sample.rgb;
            weight_sum += weight;
        }
    }
    if weight_sum <= 1e-4 { return vec3(0.0); }
    return max(sum / weight_sum, vec3(0.0));
}

// Blocked directions answer with the blocker's own light: diffuse only, under
// the material's occlusion, and never part of the occlusion loss.
fn screen_bounce_light(input: VertexOutput, base: vec3<f32>, metalness: f32, ao: f32) -> vec3<f32> {
    return base * (1.0 - metalness) * ao * screen_bounce(input);
}
