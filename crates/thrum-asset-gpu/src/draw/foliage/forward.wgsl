@group(2) @binding(6) var<uniform> plant_sample: PlantSample;
@group(2) @binding(7) var plant_mask: texture_2d<f32>;

@vertex fn plant_vertex(input: PlantVertex) -> VertexOutput {
    let model = mat4x4(input.model0, input.model1, input.model2, input.model3);
    let weight = plant_weight(input.uv);
    let world = vec4(plant_sunk(model, plant_position(input, model, weight, plant_sample.current), input.cover.z), 1.0);
    var output = cooked_vertex_at(view, input.position, input.normal_oct, input.uv, model, 0u);
    output.position = view.view_proj * world;
    output.current_clip = view.unjittered_view_proj * world;
    output.world_position = world.xyz;
    output.plant_cover = input.cover.xy;
    if plant_sample.previous.w > 0.0 && input.history_flag > 0.5 {
        let previous = vec4(plant_sunk(model, plant_position(input, model, weight, plant_sample.previous), input.cover.w), 1.0);
        output.history_valid = 1u;
        output.clip_delta = view.previous_view_proj * previous - output.current_clip;
    }
    return output;
}
