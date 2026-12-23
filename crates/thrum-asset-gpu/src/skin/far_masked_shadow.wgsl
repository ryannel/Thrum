
@vertex fn masked_vertex(input: SkinInput, @builtin(instance_index) index: u32) -> MaskedCaster {
    return MaskedCaster(skin_caster_position(input, index), input.uv);
}
