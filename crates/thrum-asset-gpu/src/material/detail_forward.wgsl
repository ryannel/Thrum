@fragment fn cooked_detail_fragment(input: VertexOutput,
    @builtin(front_facing) front_facing: bool) -> OpaqueFragmentOutput {
    return opaque_fragment_output(input,
        shade_cooked_detail(input, unshadowed_receiver(input), front_facing, false));
}

@fragment fn cooked_detail_shadowed_fragment(input: VertexOutput,
    @builtin(front_facing) front_facing: bool) -> OpaqueFragmentOutput {
    return opaque_fragment_output(input,
        shade_cooked_detail(input, forward_shadow_receiver(input), front_facing, true));
}
