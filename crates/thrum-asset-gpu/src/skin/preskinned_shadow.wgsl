@group(0) @binding(0) var<uniform> light_view_projection: mat4x4<f32>;
@group(1) @binding(4) var<storage, read> skin_instance: SkinInstance;

struct DeformedShadowInput {
    @location(0) position: vec3<f32>,
}

fn skin_caster_position(position: vec3<f32>) -> vec4<f32> {
    return light_view_projection * skin_instance.current_model * vec4(position, 1.0);
}

@vertex fn skin_caster(input: DeformedShadowInput) -> @builtin(position) vec4<f32> {
    return skin_caster_position(input.position);
}
