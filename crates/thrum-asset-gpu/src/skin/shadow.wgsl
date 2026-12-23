@group(0) @binding(0) var<uniform> light_view_projection: mat4x4<f32>;
@group(1) @binding(4) var<storage, read> skin_instance: SkinInstance;

fn skin_caster_position(input: SkinInput) -> vec4<f32> {
    let w = input.weight;
    let transform = skin_instance.palette[input.joint.x].current * w.x
        + skin_instance.palette[input.joint.y].current * w.y
        + skin_instance.palette[input.joint.z].current * w.z
        + skin_instance.palette[input.joint.w].current * w.w;
    return light_view_projection * skin_instance.current_model
        * vec4((transform * vec4(input.position, 1.0)).xyz, 1.0);
}

@vertex fn skin_caster(input: SkinInput) -> @builtin(position) vec4<f32> {
    return skin_caster_position(input);
}
