struct FoamHull {
    location_axis: vec4<f32>,
    extent_rate: vec4<f32>,
    velocity: vec4<f32>,
}
struct FoamSettings {
    origins: array<vec4<i32>, 4>,
    banks: vec4<u32>,
    time_wind: vec4<f32>,
    camera: vec4<f32>,
    jacobian_variance: vec4<f32>,
    long_bounds: vec4<f32>,
    hulls: array<FoamHull, HULL_LIMIT>,
    components: array<Component, COMPONENT_LIMIT>,
    window: vec4<u32>,
    hold: vec4<f32>, // elapsed hold, presentation seconds, open crest foam, unused
}
struct SprayParcel {
    origin_time: vec4<f32>,
    drift_cover_seed: vec4<f32>,
}
struct FoamEndpoints {
    stocks: array<vec4<f32>, FOAM_STOCK_RECORDS>,
    coarse_deficit: array<f32, FOAM_HANDOFF_CELLS>,
    spray: array<SprayParcel>,
}
@group(3) @binding(9) var<storage, read> foam_stocks: FoamEndpoints;
@group(3) @binding(10) var<uniform> foam_settings: FoamSettings;

fn spray_life(seed: f32) -> f32 { return mix(0.65, 1.10, seed); }

