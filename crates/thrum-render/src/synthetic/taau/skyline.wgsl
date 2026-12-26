// At native resolution a held camera tests the same pixel at 32 repeating
// subpixel positions. Retain one bit per raster depth test. Never reuse
// colour, cloud motion or depth from behind the silhouette.
//
// The 11 + 11 + 10 bits fit in three exactly representable RGBA16Float
// integers. The sample count in [-5,-4) distinguishes these bits from
// surface colour, invalid, pair and fine coverage history.
fn is_skyline(tag: f32) -> bool {
    return tag >= -5.0 && tag < -4.0;
}
fn pack_skyline(mask: u32, count: u32) -> vec4<f32> {
    let parts = vec3(mask & 2047u,(mask >> 11u) & 2047u,mask >> 22u);
    return vec4(vec3<f32>(parts),-4.0-f32(count)/32.0);
}
fn skyline_mask(tap: vec4<f32>) -> u32 {
    let parts = vec3<u32>(tap.rgb);
    if skyline_count(tap.a) <= 8u { return parts.x; }
    return parts.x | (parts.y << 11u) | (parts.z << 22u);
}
fn skyline_count(tag: f32) -> u32 {
    return u32((-4.0-tag)*32.0);
}
fn advance_skyline(tap: vec4<f32>, occupied: bool, limit: u32) -> vec4<f32> {
    var count = 1u;
    var mask = u32(occupied);
    if is_skyline(tap.a) {
        count = min(limit,1u+skyline_count(tap.a));
        mask = (mask | (skyline_mask(tap) << 1u)) & (0xffffffffu >> (32u-count));
    }
    return pack_skyline(mask,count);
}
fn skyline_fraction(tap: vec4<f32>) -> f32 {
    return f32(countOneBits(skyline_mask(tap)))/f32(skyline_count(tap.a));
}

// A homogeneous tap also records the last raster test. When a fine
// twig enters the footprint, keep that one bit so its first hit cannot
// turn an entire sky pixel opaque. Ignore the previous colour.
fn skyline_seed(tap: vec4<f32>) -> vec4<f32> {
    if tap.a < 0.0 { return tap; }
    let hit = tap.a > 0.0;
    var seed = pack_skyline(u32(hit),1u);
    seed.y = f32(hit);
    return seed;
}

// A moving silhouette can leave too few raster tests for a stable
// fraction. While the mask fits in the first lane, use the spare lanes
// for two recent spatial estimates. Never accumulate resolved colour.
fn skyline_estimate(state: ptr<function,vec4<f32>>, old: vec4<f32>, spatial: f32, steps: f32) -> f32 {
    let count = skyline_count((*state).a);
    let exact = skyline_fraction(*state);
    if count > 8u { return exact; }
    let prior = count >= 2u && is_skyline(old.a) && skyline_count(old.a) <= 8u;
    let samples = select(vec2(spatial),old.yz,prior);
    (*state).y = spatial;
    (*state).z = samples.x;
    let recent = clamp(steps-vec2(1.0,2.0),vec2(0.0),vec2(1.0));
    let weights = vec2(recent.x,select(0.0,recent.y,count >= 3u));
    let estimated = (spatial+dot(weights,samples))/(1.0+weights.x+weights.y);
    // At a nearly still edge keep a sharp silhouette even as an outer
    // neighbour enters and leaves the footprint between jitter phases.
    return mix(estimated,exact,smoothstep(0.0,7.0,steps));
}

// Colour both sides from current samples. If a thin edge disappears
// from the central 3 by 3, allow the surrounding ring to supply colour
// only while the previous footprint contains both sky and surface.
// With either side missing discard the estimate entirely.
fn resolve_skyline(p: vec2<i32>, extent: vec2<u32>, occupied: bool, local: bool) -> CoverageMatch {
    let none = CoverageMatch(vec3(0.0),vec4(0.0));
    let old = textureLoad(history,p,0);
    if !local {
        if !is_skyline(old.a) { return none; }
        let bits = skyline_mask(old);
        if bits == 0u || bits == (0xffffffffu >> (32u-skyline_count(old.a))) { return none; }
    }
    var surface = vec4(0.0);
    var sky = vec4(0.0);
    var speed = 0.0;
    var strongest = -1.0;
    var selected = p;
    let radius = select(1,2,!local);
    for (var y = -radius; y < radius + 1; y++) {
        for (var x = -radius; x < radius + 1; x++) {
            let d = vec2<f32>(f32(x),f32(y))-params.jitter.xy;
            let w = coverage_filter(d.x,!local)*coverage_filter(d.y,!local);
            let at = bounded(p+vec2(x,y),extent);
            let z = textureLoad(depth,at,0);
            let colour_now = textureLoad(colour,at,0).rgb;
            if z > 0.0 {
                surface += vec4(colour_now,1.0)*w;
                speed = max(speed,length(textureLoad(motion,at,0).xy));
                if w > strongest { selected = at; strongest = w; }
            } else {
                sky += vec4(colour_now,1.0)*w;
            }
        }
    }
    if surface.a <= 0.0 || sky.a <= 0.0 { return none; }

    // Only occupancy survives. Distrust a reactive foreground. Limit
    // history to half a pixel of travel at the fastest observed speed.
    let reset = textureLoad(reactive,selected,0).r >= 1.0;
    let steps = select(min(31.0,0.5/max(speed,1e-4)),0.0,reset);
    let limit = 1u+u32(steps);
    if !local && limit < 8u { return none; }
    let previous = skyline_seed(old);
    var state = advance_skyline(previous,occupied,limit);
    let fraction = skyline_estimate(&state,previous,surface.a/(surface.a+sky.a),steps);
    return CoverageMatch(blend_shown(sky.rgb/sky.a,surface.rgb/surface.a,fraction),state);
}
