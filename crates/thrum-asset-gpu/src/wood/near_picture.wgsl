// What the picture shows of a wood. Whatever has holes is laid down by its depth alone first, so that of
// all the leaves in a line of sight only the nearest is lit.

@fragment fn wood_fill(input: WoodOutput) {
    if wood_thins && wood_leaves_out(input.position.xy, input.plant_cover) { discard; }
    if model_cutout {
        let material = materials[0];
        let alpha = textureSampleBias(base_textures, material_sampler, input.uv,
            i32(material.texture_layers.x), view.mip_bias).a;
        if alpha * material.base.a < material.emissive_cutoff.w { discard; }
    }
}

@fragment fn wood_card_fill(input: WoodCard) {
    if wood_leaves_out(input.position.xy, unpack2x16unorm(input.more.x)) { discard; }
    let seen = wood_seen(input);
    if seen.cover < wood_cut(input.position.xy, seen.level) { discard; }
}

@fragment fn wood_fragment(input: WoodOutput, @builtin(front_facing) front_facing: bool)
    -> OpaqueFragmentOutput {
    let plain = wood_plain(input);
    return opaque_fragment_output(plain,
        wood_shade(input, plain, unshadowed_receiver(plain), front_facing, false));
}

@fragment fn wood_shadowed_fragment(input: WoodOutput, @builtin(front_facing) front_facing: bool)
    -> OpaqueFragmentOutput {
    let plain = wood_plain(input);
    return opaque_fragment_output(plain,
        wood_shade(input, plain, forward_shadow_receiver(plain), front_facing, true));
}

@fragment fn wood_card_fragment(input: WoodCard) -> OpaqueFragmentOutput {
    let seen = wood_seen(input);
    let plain = wood_card_plain(input, seen);
    return opaque_fragment_output(plain,
        wood_card_shade(input, plain, seen, unshadowed_receiver(plain), false));
}

@fragment fn wood_card_shadowed_fragment(input: WoodCard) -> OpaqueFragmentOutput {
    let seen = wood_seen(input);
    let plain = wood_card_plain(input, seen);
    return opaque_fragment_output(plain,
        wood_card_shade(input, plain, seen, forward_shadow_receiver(plain), true));
}
