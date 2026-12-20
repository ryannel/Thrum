@group(0) @binding(0) var<uniform> light_view_projection: mat4x4<f32>;
@group(2) @binding(0) var<uniform> plant_sample: PlantSample;
@group(2) @binding(1) var plant_mask: texture_2d<f32>;
@group(2) @binding(2) var plant_base: texture_2d<f32>;
@group(2) @binding(3) var plant_sampler: sampler;

struct PlantCaster {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) @interpolate(flat) cover: vec2<f32>,
}

@vertex fn plant_shadow(input: PlantVertex) -> PlantCaster {
    let model = mat4x4(input.model0, input.model1, input.model2, input.model3);
    let position = plant_sunk(model,
        plant_position(input, model, plant_weight(input.uv), plant_sample.current), input.cover.z);
    return PlantCaster(light_view_projection * vec4(position, 1.0), input.uv, input.cover.xy);
}

// Fine Sun layers dissolve a crossover by the same intervals as the view, per shadow texel.
@fragment fn plant_shadow_dissolve(input: PlantCaster) {
    if plant_dissolved(input.position.xy, input.cover) { discard; }
}

@fragment fn plant_shadow_cutout(input: PlantCaster) {
    if plant_rejected(textureSample(plant_base, plant_sampler, input.uv).a) { discard; }
    if plant_dissolved(input.position.xy, input.cover) { discard; }
}
