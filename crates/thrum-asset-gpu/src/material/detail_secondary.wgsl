@fragment fn cooked_detail_secondary_fragment(input: VertexOutput,
    @builtin(front_facing) front_facing: bool) -> SecondaryOpaqueOutput {
    let receiver = unshadowed_receiver(input);
    if outside_secondary_clip(input) { discard; }
    return secondary_fragment_output(shade_cooked_detail(input, receiver, front_facing, false));
}

@fragment fn cooked_detail_secondary_shadowed_fragment(input: VertexOutput,
    @builtin(front_facing) front_facing: bool) -> SecondaryOpaqueOutput {
    let receiver = forward_shadow_receiver(input);
    if outside_secondary_clip(input) { discard; }
    return secondary_fragment_output(shade_cooked_detail(input, receiver, front_facing, true));
}
