struct FoamHull {
    location_axis: vec4<f32>,
    extent_rate: vec4<f32>, // half extents, drag power (W), propeller depth (m)
    velocity: vec4<f32>, // velocity x/z (m/s), applied thrust x/z (N)
    section: vec4<f32>, // transom half-width (-1 for standard), aft/fore weights, yaw rate
}
// Velocity at a point of the rigid waterplane. World +Y rotates +X
// toward -Z. The offset is measured from the footprint midpoint.
fn contact_velocity(hull: FoamHull, offset: vec2<f32>) -> vec2<f32> {
    return hull.velocity.xy + hull.section.w * vec2(offset.y, -offset.x);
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
    strikes:array<vec4<f32>,IMPACT_LIMIT>, // XZ, radius, downward impulse
    release:array<vec4<f32>,IMPACT_LIMIT>, // time, salt, slot, unused
    // Fixed footer read by the submitted-frame browser probe.
    window: vec4<u32>, // size, old size, linked-sheet seconds, tick lead (both in f32 bits)
    hold: vec4<f32>, // elapsed hold, presentation seconds, open crest foam, impact count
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

// Below 448 are crest, impact and ordinary contact parcels. A free
// bow fan stores launch speed like a strike. The attached sheet uses
// the higher range to identify adjacent stations in the hull bank.
const BOW_FAN = 448.0;
const BOW_CODE = 512.0;
const BOW_STATIONS = 16u;
const BOW_LIFE = 0.12;
const MAX_FAN_LIFE = 1.08;

fn spray_life(seed: f32) -> f32 {
    if seed >= BOW_CODE {return BOW_LIFE;}
    if seed >= 384.0 {
        let base = select(384., BOW_FAN, seed >= BOW_FAN);
        return clamp(2. * (floor(seed) - base) * 0.25 / 9.81, 0.12, MAX_FAN_LIFE);
    }
    if seed >= 256.0 {return 0.18;}
    if seed >= 192.0 {return 1.08;}
    if seed >= 128.0 {return clamp(2.0*(floor(seed)-128.0)*0.25/9.81,0.12,1.08);}
    if seed >= 64.0 {return clamp(2.0*(floor(seed)-64.0)*0.25/9.81,0.18,0.91);}
    if seed >= 4.0 { return mix(0.52, 1.10, fract(seed)); }
    if seed >= 2.0 { return mix(0.28, 0.63, fract(seed)); }
    return mix(0.65, 1.10, seed);
}

