// Shared by the colour and Sun caster entries. UV0 resolves the exact cooked vertex's
// padded wind-mask address. No mip filtering: a planted root has zero in both channels.
struct PlantSample {
    // Committed horizontal wind (m/s), presentation time (s), positive for cutouts.
    current: vec4<f32>,
    // Retained wind, time, and whether the same material point has correspondence.
    previous: vec4<f32>,
}

struct PlantVertex {
    @location(0) position: vec3<f32>,
    @location(1) normal_oct: vec2<f32>,
    @location(2) uv: vec2<f32>,
    @location(3) model0: vec4<f32>,
    @location(4) model1: vec4<f32>,
    @location(5) model2: vec4<f32>,
    @location(6) model3: vec4<f32>,
    @location(7) phase: f32,
    // The planting's unorm8 RGB in the low three bytes; bit 24 when it was drawn last frame.
    @location(8) colour_history: u32,
    // Tier coverage interval [lo, hi), then the current and retained root-sink weights.
    @location(9) cover: vec4<f32>,
}

fn plant_weight(uv: vec2<f32>) -> vec2<f32> {
    let size = vec2<i32>(textureDimensions(plant_mask));
    return textureLoad(plant_mask, clamp(vec2<i32>(uv * vec2<f32>(size)), vec2(0), size - 1), 0).rg;
}

fn plant_position(input: PlantVertex, model: mat4x4<f32>, weight: vec2<f32>, frame: vec4<f32>) -> vec3<f32> {
    let broad = frame.z * 1.15 + input.phase;
    let branch = frame.z * 2.8 + input.phase + dot(input.position, vec3(0.61, 0.39, 0.74));
    let fine = vec2(sin(branch), cos(branch * 1.65 + input.phase));
    // Both terms are exactly zero in still air; their sum is bounded by 0.07 metres per m/s.
    let bend = frame.xy * (0.036 + 0.014 * sin(broad)) * weight.r;
    let flutter = fine * min(length(frame.xy), 12.0) * 0.014 * weight.g;
    return (model * vec4(input.position, 1.0)).xyz + vec3(bend.x + flutter.x, 0.0, bend.y + flutter.y);
}

// A terminal plant sinks into its planted root: every deformed point, wind included, contracts
// toward the root by its root-sink weight, 1 standing whole and 0 gone.
fn plant_sunk(model: mat4x4<f32>, position: vec3<f32>, sink: f32) -> vec3<f32> {
    let root = model[3].xyz;
    return root + (position - root) * sink;
}

override plant_alpha_cutoff: f32 = 0.0;
fn plant_rejected(alpha: f32) -> bool {
    return plant_sample.current.w > 0.0 && alpha < plant_alpha_cutoff;
}
