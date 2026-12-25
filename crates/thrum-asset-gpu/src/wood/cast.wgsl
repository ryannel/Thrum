// What a wood casts into a map of the Sun, after bend.wgsl.
@group(0) @binding(0) var<uniform> light_view_projection: mat4x4<f32>;

fn wood_cast_at(position: vec3<f32>, plant: WoodPlant) -> vec4<f32> {
    let world = wood_stands(wood_own(position, plant), plant, plant.lean.xy, plant.turn.z);
    return light_view_projection * vec4(world, 1.0);
}

@vertex fn wood_caster(@location(0) position: vec3<f32>, plant: WoodPlant)
    -> @builtin(position) vec4<f32> {
    return wood_cast_at(position, plant);
}

@vertex fn wood_masked_caster(@location(0) position: vec3<f32>, @location(2) uv: vec2<f32>,
                              plant: WoodPlant) -> MaskedCaster {
    return MaskedCaster(wood_cast_at(position, plant), uv);
}
