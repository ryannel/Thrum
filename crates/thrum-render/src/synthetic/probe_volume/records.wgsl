// What the probe volume holds and where, shared by each shader that fills or reads it. Its sizes come
// before this file, from `records_wgsl`.

struct ProbeCascade {
    origin_cell: vec3<i32>,
    spacing: f32,
    prev_origin_cell: vec3<i32>,
    reset: u32,
}

struct ProbeState {
    offset: vec3<f32>,
    state: u32,
    // [mean, variance, evidence of a change, updates left to follow it] of the light its rays see.
    seen: vec4<f32>,
}

// One step that updates probes.
struct ProbeVolumeConfig {
    cascades: array<ProbeCascade, 4>,
    // [frame index, one in how many probes updates, probes updated, 1 to start all of them anew]
    schedule: vec4<u32>,
    // 1 in a step of a fill.
    filling: u32,
    // The finest grid whose means start again with this step.
    anew_from: u32,
    // Rays for each probe, PROBE_RAYS at most.
    rays: u32,
    // The most of its old light that a settled probe keeps.
    hysteresis: f32,
    ray_rot_x: vec4<f32>,
    ray_rot_y: vec4<f32>,
    ray_rot_z: vec4<f32>,
}

// What a reader of the volume binds: the grids where this picture finds them, and every probe.
struct ProbeVolume {
    cascades: array<ProbeCascade, 4>,
    padding: array<vec4<u32>, 8>,
    states: array<ProbeState, PROBE_COUNT>,
}

// A probe holds two maps of all directions, the light from each and how far it sees that way. Each
// is a square tile of one atlas, which has a layer for each cascade, with a border of one texel. The
// tiles of distances come first and serve four probes, one to a channel: those 32 apart, which every
// step updates together.
fn probe_distance_tile(probe: u32) -> vec2<u32> {
    let tile = probe / 128u * 32u + probe % 32u;
    let across = PROBE_ATLAS_SIZE.x / PROBE_DISTANCE_TILE;
    return PROBE_DISTANCE_TILE * vec2<u32>(tile % across, tile / across);
}

fn probe_distance_channel(probe: u32) -> u32 {
    return probe / 32u % 4u;
}

fn probe_light_tile(probe: u32) -> vec2<u32> {
    let across = PROBE_ATLAS_SIZE.x / PROBE_LIGHT_TILE;
    return PROBE_LIGHT_TILE * vec2<u32>(probe % across, probe / across) + vec2<u32>(0u, PROBE_LIGHT_ROW);
}
