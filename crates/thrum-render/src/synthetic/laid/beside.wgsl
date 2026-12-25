@fragment fn laid_secondary_fragment(input: VertexOutput, @location(9) place: vec3<f32>,
    @location(10) facing: vec3<f32>, @builtin(front_facing) front_facing: bool) -> SecondaryOpaqueOutput {
    laid_place = place;
    laid_facing = facing;
    let receiver = unshadowed_receiver(input);
    if outside_secondary_clip(input) { discard; }
    return secondary_fragment_output(laid_shade(input, receiver, front_facing, false));
}

@fragment fn laid_secondary_shadowed_fragment(input: VertexOutput, @location(9) place: vec3<f32>,
    @location(10) facing: vec3<f32>, @builtin(front_facing) front_facing: bool) -> SecondaryOpaqueOutput {
    laid_place = place;
    laid_facing = facing;
    let receiver = forward_shadow_receiver(input);
    if outside_secondary_clip(input) { discard; }
    return secondary_fragment_output(laid_shade(input, receiver, front_facing, true));
}
