@group(2) @binding(6) var<uniform> plant_sample: PlantSample;
@group(2) @binding(7) var plant_mask: texture_2d<f32>;

// The planting's linear colour, multiplied into the base colour after any hook and before lighting.
fn plant_coloured(record: MaterialRecord, input: VertexOutput) -> MaterialRecord {
    var result = record;
    result.base = vec4(record.base.rgb * unpack4x8unorm(input.material).rgb, record.base.a);
    return result;
}

@vertex fn plant_vertex(input: PlantVertex) -> VertexOutput {
    let model = mat4x4(input.model0, input.model1, input.model2, input.model3);
    let weight = plant_weight(input.uv);
    let world = vec4(plant_sunk(model, plant_position(input, model, weight, plant_sample.current), input.cover.z), 1.0);
    var output = cooked_vertex_at(view, input.position, input.normal_oct, input.uv, model, 0u);
    output.position = view.view_proj * world;
    output.current_clip = view.unjittered_view_proj * world;
    output.world_position = world.xyz;
    output.plant_cover = input.cover.xy;
    // Every plant of a batch shades with its one material record, so the index carries its colour.
    output.material = input.colour_history;
    if plant_sample.previous.w > 0.0 && (input.colour_history >> 24u) != 0u {
        let previous = vec4(plant_sunk(model, plant_position(input, model, weight, plant_sample.previous), input.cover.w), 1.0);
        output.history_valid = 1u;
        output.clip_delta = view.previous_view_proj * previous - output.current_clip;
    }
    return output;
}
