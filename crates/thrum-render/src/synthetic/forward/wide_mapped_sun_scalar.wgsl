fn caster_cell_gaps(layer: u32, receiver: CascadeReceiver, first: vec2<f32>, size: f32,
    phase: vec2<f32>) -> vec4<f32> {
    var gaps: vec4<f32>;
    for (var corner = 0u; corner < 4u; corner++) {
        let step = vec2(f32(corner & 1u), f32(corner >> 1u));
        let texel = vec2<i32>(clamp(first + step, vec2(0.0), vec2(size - 1.0)));
        gaps[corner] = caster_gap(layer, receiver, texel, size, phase);
    }
    return gaps;
}
