
@vertex fn masked_vertex(input: SkinInput) -> MaskedCaster {
    return MaskedCaster(skin_caster_position(input), input.uv);
}
