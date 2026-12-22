struct LensHullHistory {
    low: vec4<f32>,
    high: vec4<f32>,
    before_from_world: mat4x4<f32>,
}
struct LensParameters {
    before_projection: mat4x4<f32>,
    before_extent: vec2<u32>,
    extent: vec2<u32>,
    state: vec4<u32>,
    hull_count: vec4<u32>,
    hulls: array<LensHullHistory, 16>,
}
// Read just the prefix common to LensRead and LensWrite. The binding ends
// after the bed samples, before the compute-only list of displaced faces.
struct LensHistory {
    cut: vec4<u32>,
    frame: LensParameters,
    bed: array<vec4<f32>>,
}
@group(3) @binding(36) var<storage, read> lens_history: LensHistory;
@group(3) @binding(37) var lens_coverage_image: texture_2d_array<f32>;

fn water_at_lens(pixel: vec2<i32>) -> bool {
    if lens_history.frame.state.y == 0u { return false; }
    return textureLoad(lens_coverage_image, pixel, i32(lens_history.frame.state.x), 0).x > 0.0;
}
