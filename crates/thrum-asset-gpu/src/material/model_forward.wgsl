@fragment fn model_fragment(input: VertexOutput,
    @builtin(front_facing) front_facing: bool) -> OpaqueFragmentOutput {
    return opaque_fragment_output(input,
        shade_model(input, unshadowed_receiver(input), front_facing, false));
}

@fragment fn model_shadowed_fragment(input: VertexOutput,
    @builtin(front_facing) front_facing: bool) -> OpaqueFragmentOutput {
    return opaque_fragment_output(input,
        shade_model(input, forward_shadow_receiver(input), front_facing, true));
}
