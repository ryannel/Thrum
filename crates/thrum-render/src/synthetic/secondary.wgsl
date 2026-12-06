@group(0) @binding(6) var<uniform> secondary_view: SecondaryViewRecord;

struct SecondaryOpaqueOutput {
    @location(0) colour: vec4<f32>,
    @builtin(sample_mask) coverage: u32,
}

fn outside_secondary_clip(input: VertexOutput) -> bool {
    return secondary_view.options.x > 0.0
        && dot(secondary_view.clip_plane, vec4(input.world_position, 1.0)) < 0.0;
}

fn secondary_fragment_output(colour: vec4<f32>) -> SecondaryOpaqueOutput {
    return SecondaryOpaqueOutput(vec4(colour.rgb, 1.0), 0xffffffffu);
}

@fragment fn secondary_fragment(input: VertexOutput,
    @builtin(front_facing) front_facing: bool) -> SecondaryOpaqueOutput {
    let receiver = unshadowed_receiver(input);
    if outside_secondary_clip(input) { discard; }
    return secondary_fragment_output(shade(input, receiver, front_facing, false));
}

@fragment fn secondary_shadowed_fragment(input: VertexOutput,
    @builtin(front_facing) front_facing: bool) -> SecondaryOpaqueOutput {
    let receiver = forward_shadow_receiver(input);
    if outside_secondary_clip(input) { discard; }
    return secondary_fragment_output(shade(input, receiver, front_facing, true));
}
