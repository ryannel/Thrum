struct FragmentOutput {
    @location(0) colour: vec4<f32>,
    @location(1) motion: vec2<f32>,
    @location(2) reactive: f32,
}
// Explicit coverage prevents Metal triangle merging from borrowing a neighbour
// primitive's interpolants for derivative/helper lanes. All samples stay covered;
// the ordinary depth test still owns visibility. Volumes keep FragmentOutput.
// On Metal shaders/covered_edges.rs puts another guard in the mask's place.
struct OpaqueFragmentOutput {
    @location(0) colour: vec4<f32>,
    @location(1) motion: vec2<f32>,
    @location(2) reactive: f32,
    @builtin(sample_mask) coverage: u32,
}
fn motion_vector(input: VertexOutput) -> vec2<f32> {
    let current = input.current_clip;
    let delta = input.clip_delta;
    let previous_w = current.w + delta.w;
    if input.history_valid == 0u || current.w <= 0.0 || previous_w <= 0.0 {
        return vec2(MAX_FINITE_HALF);
    }
    let difference = (delta.xy * current.w - current.xy * delta.w)
        / (current.w * previous_w);
    return clamp(difference * vec2(0.5, -0.5) * view_aux.viewport_inv_viewport.xy,
        vec2(-MAX_FINITE_HALF), vec2(MAX_FINITE_HALF));
}
fn unshadowed_receiver(input: VertexOutput) -> ShadowReceiver {
    return ShadowReceiver(input.world_position,vec3(0.0),vec3(0.0),input.normal);
}

fn forward_shadow_receiver(input: VertexOutput) -> ShadowReceiver {
    return ShadowReceiver(input.world_position,dpdx(input.world_position),
        dpdy(input.world_position),normalize(input.normal));
}

fn opaque_fragment_output(input: VertexOutput, colour: vec4<f32>) -> OpaqueFragmentOutput {
    return OpaqueFragmentOutput(colour, motion_vector(input), select(0.0, 1.0, input.history_valid == 0u), 0xffffffffu);
}

@fragment fn fragment(input:VertexOutput, @builtin(front_facing) front_facing: bool)->OpaqueFragmentOutput {
    return opaque_fragment_output(input, shade(input, unshadowed_receiver(input), front_facing, false));
}

@fragment fn shadowed_fragment(input:VertexOutput, @builtin(front_facing) front_facing: bool)->OpaqueFragmentOutput {
    return opaque_fragment_output(input, shade(input, forward_shadow_receiver(input), front_facing, true));
}
