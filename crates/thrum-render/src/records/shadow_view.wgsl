struct ShadowView {
    light_view_proj: mat4x4<f32>,
    // Minimum caster width, lateral guard, whether the pipeline settles depth
    // past the ends of the range itself, reserved.
    minimum_cast_width: vec4<f32>,
    // The part of the map that is drawn: low x and y, then high, in clip space.
    drawn_part: vec4<f32>,
}

fn shadow_cast_width(instance: InstanceRecord) -> f32 {
    return instance.normal[0].w;
}

fn shadow_rejects_width(width: f32, minimum: f32) -> bool {
    return width < minimum;
}
