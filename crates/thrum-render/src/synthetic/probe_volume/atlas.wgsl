// What a probe holds for a direction. Shared by what fills the volume and what reads it.
//
// Expects `probe_atlas` and `probe_sampler`.

fn probe_oct_encode(dir: vec3<f32>) -> vec2<f32> {
    let sum = abs(dir.x) + abs(dir.y) + abs(dir.z);
    if sum <= 1e-12 {
        return vec2<f32>(0.0, 0.0);
    }
    var p = dir.xy / sum;
    if dir.z < 0.0 {
        let sx = select(-1.0, 1.0, p.x >= 0.0);
        let sy = select(-1.0, 1.0, p.y >= 0.0);
        p = vec2<f32>((1.0 - abs(p.y)) * sx, (1.0 - abs(p.x)) * sy);
    }
    return p;
}

// What the tile that starts at `tile` and is `side` across inside its border holds for a direction.
// `encoded` is that direction from `probe_oct_encode`, which a caller works out once for eight probes.
fn probe_held(cascade_idx: u32, tile: vec2<u32>, side: u32, encoded: vec2<f32>) -> vec4<f32> {
    let texel = vec2<f32>(tile + vec2<u32>(1u)) + (encoded * 0.5 + vec2<f32>(0.5)) * f32(side);
    return textureSampleLevel(probe_atlas, probe_sampler, texel / vec2<f32>(PROBE_ATLAS_SIZE), i32(cascade_idx), 0.0);
}

// How far a probe of a cascade sees in a direction. No probe sees further than the next ones.
fn probe_sees(cascade_idx: u32, probe: u32, direction: vec3<f32>) -> f32 {
    let held = probe_held(cascade_idx, probe_distance_tile(probe), PROBE_DISTANCE_SIDE, probe_oct_encode(direction));
    return held[probe_distance_channel(probe)];
}
