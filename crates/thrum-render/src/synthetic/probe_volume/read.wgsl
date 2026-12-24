// LIGHTING WP2: Shared probe-volume read library.
//
// Callers supply the 5 bindings (probe_config, probe_states, probe_irradiance_atlas,
// probe_distance_atlas, probe_sampler) before this file. Both the forward light step
// and RAY-TRACING's hit_radiance call `probe_irradiance(world_position, normal, fallback_sky)`.

const PROBE_STATE_NEW: u32 = 0u;
const PROBE_STATE_ACTIVE: u32 = 1u;
const PROBE_STATE_INACTIVE: u32 = 2u;
const PROBE_IRR_INTERIOR: f32 = 6.0;
const PROBE_IRR_TILE: f32 = 8.0;
const PROBE_DIST_INTERIOR: f32 = 10.0;
const PROBE_DIST_TILE: f32 = 12.0;

fn probe_rem_euclid(a: i32, b: i32) -> u32 {
    let r = a % b;
    return u32(select(r + b, r, r >= 0));
}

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

// `encoded` is a direction from `probe_oct_encode`, which a caller works out once for its eight probes.
fn probe_atlas_uv(
    storage: vec3<u32>,
    dims: vec3<u32>,
    encoded: vec2<f32>,
    interior: f32,
    tile: f32,
) -> vec2<f32> {
    let oct = encoded * 0.5 + vec2<f32>(0.5, 0.5);
    let tile_x = f32(storage.x);
    let tile_y = f32(storage.y * dims.z + storage.z);
    let local = vec2<f32>(1.0, 1.0) + oct * interior;
    let texel = vec2<f32>(tile_x * tile, tile_y * tile) + local;
    let atlas_size = vec2<f32>(f32(dims.x) * tile, f32(dims.y * dims.z) * tile);
    return texel / atlas_size;
}

struct ProbeCascadeSample {
    irradiance: vec3<f32>,
    valid: bool,
    outer_blend: f32,
}

// The least weight of probes in sight that lights a point in full.
const SEEN_WEIGHT: f32 = 0.004;
// Where too few probes see a point at its surface, they look for it this many metres further out into
// the space the surface faces. Only those of the finest grid do. In a coarser one the probes round
// that place are too far apart to tell a room from what is past its wall.
const PROBE_FURTHER_OUT: f32 = 0.5;

fn probe_index(cascade_idx: u32, storage: vec3<u32>) -> u32 {
    let dims = probe_config.dims_frame.xyz;
    return ((cascade_idx * dims.y + storage.y) * dims.z + storage.z) * dims.x + storage.x;
}

struct ProbesAround {
    // The lowest of the eight, and how far a place lies from it to the next along each axis.
    cell: vec3<i32>,
    alpha: vec3<f32>,
    // Where the lowest is stored, and the next along each axis.
    first: vec3<u32>,
    next: vec3<u32>,
}

// The eight probes of a cascade round a place, or those at the edge of its grid for one past it.
fn probes_around(cascade_idx: u32, place: vec3<f32>) -> ProbesAround {
    let c = probe_config.cascades[cascade_idx];
    let dims = probe_config.dims_frame.xyz;
    let last = vec3<f32>(dims - vec3<u32>(1u));
    let rel = clamp(place / c.spacing - (vec3<f32>(c.origin_cell) + vec3<f32>(0.5)), vec3<f32>(0.0), last);
    let base = min(floor(rel), last - vec3<f32>(1.0));
    let cell = c.origin_cell + vec3<i32>(base);
    let first = vec3<u32>(
        probe_rem_euclid(cell.x, i32(dims.x)),
        probe_rem_euclid(cell.y, i32(dims.y)),
        probe_rem_euclid(cell.z, i32(dims.z)),
    );
    return ProbesAround(cell, rel - base, first, select(first + 1u, vec3<u32>(0u), first + 1u == dims));
}

// `facing` is a surface's normal from `probe_oct_encode`.
fn probe_encoded_irradiance(cascade_idx: u32, storage: vec3<u32>, facing: vec2<f32>) -> vec3<f32> {
    let uv = probe_atlas_uv(storage, probe_config.dims_frame.xyz, facing, PROBE_IRR_INTERIOR, PROBE_IRR_TILE);
    return max(
        textureSampleLevel(probe_irradiance_atlas, probe_sampler, uv, i32(cascade_idx), 0.0).rgb,
        vec3<f32>(0.0),
    );
}

// How much further a point is from a probe than the probe sees towards it.
fn probe_overshoot(cascade_idx: u32, storage: vec3<u32>, from_probe: vec3<f32>) -> f32 {
    let distance = length(from_probe);
    if distance <= 1e-4 {
        return 0.0;
    }
    let uv = probe_atlas_uv(storage, probe_config.dims_frame.xyz, probe_oct_encode(from_probe / distance),
        PROBE_DIST_INTERIOR, PROBE_DIST_TILE);
    return max(distance - textureSampleLevel(probe_distance_atlas, probe_sampler, uv, i32(cascade_idx), 0.0).r, 0.0);
}

// In a tight corner a point may be out of every probe's sight, and some of them on the other side of
// the wall. The best guess at the point's own side is the probe that comes nearest to seeing
// it, and of those as near the dimmest, so that daylight does not run along the joints of a closed
// room. Nothing where no probe has light, or one has just come into the volume and has none yet.
fn probe_unseen(cascade_idx: u32, world_position: vec3<f32>, normal: vec3<f32>, place: vec3<f32>) -> vec4<f32> {
    let around = probes_around(cascade_idx, place);
    let spacing = probe_config.cascades[cascade_idx].spacing;
    let normal_oct = probe_oct_encode(normal);
    var sum = vec4<f32>(0.0);
    for (var i = 0u; i < 8u; i = i + 1u) {
        let off = vec3<i32>(i32(i & 1u), i32((i >> 1u) & 1u), i32((i >> 2u) & 1u));
        let storage = select(around.first, around.next, off == vec3<i32>(1));
        let st = probe_states[probe_index(cascade_idx, storage)];
        let kind = st.state & 0xffu;
        if kind == PROBE_STATE_NEW {
            return vec4<f32>(0.0);
        }
        if kind != PROBE_STATE_ACTIVE {
            continue;
        }
        let probe = (vec3<f32>(around.cell + off) + vec3<f32>(0.5)) * spacing + st.offset;
        let ahead = dot(probe - world_position, normal);
        let near = mix(vec3<f32>(1.0) - around.alpha, around.alpha, vec3<f32>(off));
        let encoded = probe_encoded_irradiance(cascade_idx, storage, normal_oct);
        let light = dot(encoded, vec3<f32>(0.2126, 0.7152, 0.0722));
        let past = probe_overshoot(cascade_idx, storage, place - probe) / 0.1;
        let weight = (near.x * near.y * near.z + 0.05) * select(1e-6, 1.0, ahead > 0.0)
            / ((pow(light, 8.0) + 1e-8) * (1.0 + pow(past, 6.0)));
        sum += vec4<f32>(encoded, 1.0) * weight;
    }
    return sum / max(sum.w, 1e-12);
}

// The light at a point on a surface from the eight probes round `place`, which is out along the
// surface's normal. Each probe counts by how near it is and how well it sees `place`. The light is in
// the atlas's encoding and times the sum of their weights, which is in `w`.
fn probe_gather(cascade_idx: u32, world_position: vec3<f32>, normal: vec3<f32>, place: vec3<f32>) -> vec4<f32> {
    let around = probes_around(cascade_idx, place);
    let spacing = probe_config.cascades[cascade_idx].spacing;
    // The spread allows for the blur of a 10x10 map in a corner of a room, and stays below the
    // thickness of a wall.
    let variance = min(0.015 * spacing * spacing, 0.015);
    let normal_oct = probe_oct_encode(normal);
    var sum = vec4<f32>(0.0);
    for (var i = 0u; i < 8u; i = i + 1u) {
        let off = vec3<i32>(i32(i & 1u), i32((i >> 1u) & 1u), i32((i >> 2u) & 1u));
        let storage = select(around.first, around.next, off == vec3<i32>(1));
        let st = probe_states[probe_index(cascade_idx, storage)];
        if (st.state & 0xffu) != PROBE_STATE_ACTIVE {
            continue;
        }
        let probe = (vec3<f32>(around.cell + off) + vec3<f32>(0.5)) * spacing + st.offset;

        // Smooth backface weight: zero for probes behind the surface.
        let to_probe = probe - world_position;
        let facing = dot(to_probe, normal) / max(length(to_probe), 1e-5);
        if facing <= 0.0 {
            continue;
        }

        // Chebyshev visibility.
        let past = probe_overshoot(cascade_idx, storage, place - probe);
        let cheb = variance / (variance + past * past);
        var seen = cheb * cheb * cheb;
        // Majercik 2019 crush threshold: drive tiny occluded weights to zero.
        if seen < 0.2 {
            seen = seen * (seen * seen) / 0.04;
        }

        let near = mix(vec3<f32>(1.0) - around.alpha, around.alpha, vec3<f32>(off));
        let w = near.x * near.y * near.z * facing * facing * seen;
        if w > 1e-6 {
            sum += vec4<f32>(probe_encoded_irradiance(cascade_idx, storage, normal_oct), 1.0) * w;
        }
    }
    return sum;
}

fn probe_sample_cascade(
    cascade_idx: u32,
    world_position: vec3<f32>,
    normal: vec3<f32>,
) -> ProbeCascadeSample {
    let c = probe_config.cascades[cascade_idx];
    // Normal bias stays below 0.2 m on cascade 0 so points on thin walls never
    // bias through to the other side, while keeping concave corners well inside.
    let biased = world_position + normal * (probe_config.params.y * c.spacing + 0.04);
    let rel = biased / c.spacing - (vec3<f32>(c.origin_cell) + vec3<f32>(0.5));
    let margin = min(rel, vec3<f32>(probe_config.dims_frame.xyz - vec3<u32>(1u)) - rel);
    let min_margin = min(margin.x, min(margin.y, margin.z));
    if min_margin < 0.0 {
        return ProbeCascadeSample(vec3<f32>(0.0), false, 1.0);
    }

    var sum = probe_gather(cascade_idx, world_position, normal, biased);
    if sum.w < SEEN_WEIGHT && cascade_idx == 0u {
        let place = biased + normal * PROBE_FURTHER_OUT;
        sum += probe_gather(cascade_idx, world_position, normal, place) * (1.0 - sum.w / SEEN_WEIGHT);
    }
    if sum.w < SEEN_WEIGHT {
        let unseen = probe_unseen(cascade_idx, world_position, normal, biased);
        if unseen.w == 0.0 {
            return ProbeCascadeSample(vec3<f32>(0.0), false, 1.0);
        }
        sum += unseen * (SEEN_WEIGHT - sum.w);
    }
    let encoded = sum.rgb / sum.w;
    // Decode from gamma-5 storage back to linear physical irradiance (3 multiplies).
    let e2 = encoded * encoded;
    return ProbeCascadeSample(e2 * e2 * encoded, true, clamp(1.0 - min_margin, 0.0, 1.0));
}

// Fraction of open sky lighting at a point, used to dim environment reflections indoors.
fn probe_open_sky(far_field: vec3<f32>, sky: vec3<f32>) -> f32 {
    let sky_lum = dot(sky, vec3<f32>(0.2126, 0.7152, 0.0722));
    if sky_lum <= 1e-4 {
        return 1.0;
    }
    let far_lum = dot(far_field, vec3<f32>(0.2126, 0.7152, 0.0722));
    return clamp(far_lum / sky_lum, 0.0, 1.0);
}

// Evaluate far-field irradiance by world position and normal only.
fn probe_irradiance(
    world_position: vec3<f32>,
    normal: vec3<f32>,
    fallback_sky: vec3<f32>,
) -> vec3<f32> {
    var result = fallback_sky;
    var found = false;
    // How much of the next cascade shows at the edge of the first that holds the point.
    var outer_share = 0.0;

    // The lookup is written once, for the cascade that holds the point and for the one past it.
    for (var c = 0u; c < 4u; c = c + 1u) {
        let sample = probe_sample_cascade(c, world_position, normal);
        if found {
            result = mix(result, select(fallback_sky, sample.irradiance, sample.valid), outer_share);
            outer_share = 0.0;
            break;
        }
        if sample.valid {
            result = sample.irradiance;
            found = true;
            outer_share = sample.outer_blend;
            if outer_share <= 0.0 {
                break;
            }
        }
    }
    // Past the last cascade there is only the sky.
    return mix(result, fallback_sky, outer_share);
}
