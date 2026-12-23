
@vertex fn masked_vertex(@location(0) position: vec3<f32>, @location(3) uv: vec2<f32>) -> MaskedCaster {
    return MaskedCaster(skin_caster_position(position), uv);
}
