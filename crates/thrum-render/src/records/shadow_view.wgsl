struct ShadowView {
    light_view_proj: mat4x4<f32>,
    // Minimum caster width, lateral guard, finite depth interval, reserved.
    minimum_cast_width: vec4<f32>,
}

fn shadow_cast_width(instance: InstanceRecord) -> f32 {
    return instance.normal[0].w;
}

fn shadow_rejects_width(width: f32, minimum: f32) -> bool {
    return width < minimum;
}
