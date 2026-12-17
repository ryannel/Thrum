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
    for (var y = -radius; y <= radius; y++) {
        for (var x = -radius; x <= radius; x++) {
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
    let limit = select(u32(clamp(0.5/max(speed,1e-4),1.0,32.0)),1u,reset);
    if !local && limit < 8u { return none; }
    let state = advance_skyline(old,occupied,limit);
    var fraction = skyline_fraction(state);
    if limit < 8u {
        let spatial = surface.a/(surface.a+sky.a);
        let confidence = smoothstep(0.0,8.0,f32(skyline_count(state.a))-1.0);
        fraction = mix(spatial,fraction,confidence);
    }
    return CoverageMatch(mix(sky.rgb/sky.a,surface.rgb/surface.a,fraction),state);
}
