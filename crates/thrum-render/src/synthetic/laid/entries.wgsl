@fragment fn laid_fragment(input: VertexOutput, @location(9) place: vec3<f32>,
    @location(10) facing: vec3<f32>, @builtin(front_facing) front_facing: bool) -> OpaqueFragmentOutput {
    laid_place = place;
    laid_facing = facing;
    return opaque_fragment_output(input, laid_shade(input, unshadowed_receiver(input), front_facing, false));
}

@fragment fn laid_shadowed_fragment(input: VertexOutput, @location(9) place: vec3<f32>,
    @location(10) facing: vec3<f32>, @builtin(front_facing) front_facing: bool) -> OpaqueFragmentOutput {
    laid_place = place;
    laid_facing = facing;
    return opaque_fragment_output(input, laid_shade(input, forward_shadow_receiver(input), front_facing, true));
}
