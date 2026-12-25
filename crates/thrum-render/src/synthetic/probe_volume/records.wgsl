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
    // Its kind, the samples in its mean and its moves, a byte each, and whether it is in the open air.
    state: u32,
    // [mean, variance, evidence of a change, pictures left to follow it] of the light its rays see.
    seen: vec4<f32>,
    // What the sky gave level ground when the probe was last updated, and how much of the probe's own
    // light comes from lamps and glowing things instead.
    sky: f32,
    lamplit: f32,
    // The step that updated it last.
    last: u32,
    // The step until which it is hurried, because something moves in its sight.
    hurry: u32,
    // A small bright place that its rays found, and the luminance there: 0 for none.
    bright: vec4<f32>,
}

// No surface near a probe in the open air is close enough to read it.
const PROBE_OPEN_AIR: u32 = 1u << 24u;
// Something that passes by has the probe inside it, and the probe keeps its light for when that has gone.
const PROBE_COVERED: u32 = 1u << 25u;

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
    // The turn of the rays of probes that are hurried, as a quaternion.
    hurried_turn: vec4<f32>,
}

// How many probes a picture's own step may update out of their turn, because they follow a change or see
// something move. A slower device takes fewer, as it does of the others.
fn probes_hurried(config: ProbeVolumeConfig) -> u32 {
    return select(0u, PROBES_HURRIED * PROBE_TURN / config.schedule.y, config.filling == 0u);
}

// A probe that follows a change or sees something move aims so many rays at a small bright place, in a cone round
// the first of them whose edge has this cosine. It aims at two at most: the place that it found itself, and one
// that a probe beside it found.
const AIMED_RAYS: u32 = 12u;
const AIMED_COS: f32 = 0.975;
const AIMED_MOST: u32 = 2u;

// A change goes on to the probe beside one that follows it, which follows it for so many pictures less.
const PROBE_CHANGE_SPREADS: f32 = 8.0;

// What a reader of the volume binds: the grids where this picture finds them, and where every probe
// stands.
struct ProbeVolume {
    cascades: array<ProbeCascade, 4>,
    // Where the camera is.
    eye: vec4<f32>,
    padding: array<vec4<u32>, 7>,
    places: array<u32, PROBE_COUNT>,
}

// A probe's kind, and how far it stands from the middle of its cell in 511ths of half a cell.
fn probe_place(kind: u32, offset: vec3<f32>, spacing: f32) -> u32 {
    let steps = vec3<u32>(round(clamp(offset / (0.5 * spacing), vec3<f32>(-1.0), vec3<f32>(1.0)) * 511.0) + 512.0);
    return kind | (steps.x << 2u) | (steps.y << 12u) | (steps.z << 22u);
}

fn probe_kind(place: u32) -> u32 {
    return place & 3u;
}

fn probe_offset(place: u32, spacing: f32) -> vec3<f32> {
    let steps = vec3<f32>(vec3<u32>(place >> 2u, place >> 12u, place >> 22u) & vec3<u32>(1023u));
    return (steps - 512.0) * (0.5 * spacing / 511.0);
}

// A probe holds two maps of all directions. One has the light from each, as its square root, and beside
// it how much open space there is round that direction. The other has how far it sees that way. Each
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
