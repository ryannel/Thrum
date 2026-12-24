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

fn probe_atlas_uv(
    storage: vec3<u32>,
    dims: vec3<u32>,
    dir: vec3<f32>,
    interior: f32,
    tile: f32,
) -> vec2<f32> {
    let oct = probe_oct_encode(dir) * 0.5 + vec2<f32>(0.5, 0.5);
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

fn probe_storage(world_cell: vec3<i32>) -> vec3<u32> {
    let dims = probe_config.dims_frame.xyz;
    return vec3<u32>(
        probe_rem_euclid(world_cell.x, i32(dims.x)),
        probe_rem_euclid(world_cell.y, i32(dims.y)),
        probe_rem_euclid(world_cell.z, i32(dims.z)),
    );
}

fn probe_index(cascade_idx: u32, storage: vec3<u32>) -> u32 {
    let dims = probe_config.dims_frame.xyz;
    return ((cascade_idx * dims.y + storage.y) * dims.z + storage.z) * dims.x + storage.x;
}

fn probe_encoded_irradiance(cascade_idx: u32, storage: vec3<u32>, normal: vec3<f32>) -> vec3<f32> {
    let uv = probe_atlas_uv(storage, probe_config.dims_frame.xyz, normal, PROBE_IRR_INTERIOR, PROBE_IRR_TILE);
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
    let uv = probe_atlas_uv(storage, probe_config.dims_frame.xyz, from_probe / distance,
        PROBE_DIST_INTERIOR, PROBE_DIST_TILE);
    return max(distance - textureSampleLevel(probe_distance_atlas, probe_sampler, uv, i32(cascade_idx), 0.0).r, 0.0);
}

// In a tight corner every probe round a point may be out of sight, some of them on the other side
// of the wall. The best guess at the point's own side is the probe that comes nearest to seeing it,
// and of those as near the dimmest, so that daylight does not run along the joints of a closed room.
fn probe_unseen(cascade_idx: u32, cell: vec3<i32>, alpha: vec3<f32>, point: vec3<f32>, biased: vec3<f32>, normal: vec3<f32>) -> vec3<f32> {
    let spacing = probe_config.cascades[cascade_idx].spacing;
    var sum = vec3<f32>(0.0);
    var weights = 0.0;
    for (var i = 0u; i < 8u; i = i + 1u) {
        let off = vec3<i32>(i32(i & 1u), i32((i >> 1u) & 1u), i32((i >> 2u) & 1u));
        let storage = probe_storage(cell + off);
        let st = probe_states[probe_index(cascade_idx, storage)];
        if (st.state & 0xffu) != PROBE_STATE_ACTIVE {
            continue;
        }
        let probe = (vec3<f32>(cell + off) + vec3<f32>(0.5)) * spacing + st.offset;
        let ahead = dot(probe - point, normal);
        let near = mix(vec3<f32>(1.0) - alpha, alpha, vec3<f32>(off));
        let encoded = probe_encoded_irradiance(cascade_idx, storage, normal);
        let light = dot(encoded, vec3<f32>(0.2126, 0.7152, 0.0722));
        let past = probe_overshoot(cascade_idx, storage, biased - probe) / 0.1;
        let weight = (near.x * near.y * near.z + 0.05) * select(1e-6, 1.0, ahead > 0.0)
            / ((pow(light, 8.0) + 1e-8) * (1.0 + pow(past, 6.0)));
        sum += encoded * weight;
        weights += weight;
    }
    return sum / max(weights, 1e-12);
}

fn probe_sample_cascade(
    cascade_idx: u32,
    world_position: vec3<f32>,
    normal: vec3<f32>,
) -> ProbeCascadeSample {
    let c = probe_config.cascades[cascade_idx];
    let dims = probe_config.dims_frame.xyz;
    let spacing = c.spacing;
    // Normal bias stays below 0.2 m on cascade 0 so points on thin walls never
    // bias through to the other side, while keeping concave corners well inside.
    let bias = normal * (probe_config.params.y * spacing + 0.04);
    let biased_pos = world_position + bias;
    let rel = biased_pos / spacing - (vec3<f32>(c.origin_cell) + vec3<f32>(0.5));
    let max_c = vec3<f32>(f32(dims.x - 1u), f32(dims.y - 1u), f32(dims.z - 1u));
    if any(rel < vec3<f32>(0.0)) || any(rel > max_c) {
        return ProbeCascadeSample(vec3<f32>(0.0), false, 1.0);
    }

    let margin = min(rel, max_c - rel);
    let min_margin = min(margin.x, min(margin.y, margin.z));
    let outer_blend = clamp(1.0 - min_margin, 0.0, 1.0);

    let base_cell_f = min(floor(rel), max_c - vec3<f32>(1.0));
    let base_cell = vec3<i32>(base_cell_f);
    let alpha = clamp(rel - base_cell_f, vec3<f32>(0.0), vec3<f32>(1.0));

    var sum_irr = vec3<f32>(0.0);
    var sum_w = 0.0;
    var fresh = false;

    for (var i = 0u; i < 8u; i = i + 1u) {
        let off = vec3<i32>(i32(i & 1u), i32((i >> 1u) & 1u), i32((i >> 2u) & 1u));
        let wc = c.origin_cell + base_cell + off;
        let sc = probe_storage(wc);
        let st = probe_states[probe_index(cascade_idx, sc)];
        let kind = st.state & 0xffu;
        fresh |= kind == PROBE_STATE_NEW;
        if kind != PROBE_STATE_ACTIVE {
            continue;
        }
        let probe_pos = (vec3<f32>(wc) + vec3<f32>(0.5)) * spacing + st.offset;

        let tri = mix(vec3<f32>(1.0) - alpha, alpha, vec3<f32>(off));
        let w_tri = tri.x * tri.y * tri.z;

        // Smooth backface weight: zero for probes behind the surface.
        let to_probe = probe_pos - world_position;
        let to_probe_len = length(to_probe);
        var facing = 1.0;
        if to_probe_len > 1e-5 {
            facing = dot(to_probe / to_probe_len, normal);
        }
        if facing <= 0.0 {
            continue;
        }
        let w_facing = facing * facing;

        // Chebyshev visibility test from biased_pos.
        let from_probe = biased_pos - probe_pos;
        let past = probe_overshoot(cascade_idx, sc, from_probe);
        // The spread allows for the blur of a 10x10 map in a corner of a room, and stays below the
        // thickness of a wall.
        let variance = min(0.015 * spacing * spacing, 0.015);
        let cheb = variance / (variance + past * past);
        var w_vis = cheb * cheb * cheb;
        // Majercik 2019 crush threshold: drive tiny occluded weights to zero.
        if w_vis < 0.2 {
            w_vis = w_vis * (w_vis * w_vis) / 0.04;
        }

        let w = w_tri * w_facing * w_vis;
        if w <= 1e-6 {
            continue;
        }

        sum_irr += probe_encoded_irradiance(cascade_idx, sc, normal) * w;
        sum_w += w;
    }

    // A probe that has just come into the volume has no light yet. The next cascade does.
    if fresh && sum_w < SEEN_WEIGHT {
        return ProbeCascadeSample(vec3<f32>(0.0), false, 1.0);
    }
    var avg_encoded = sum_irr / max(sum_w, SEEN_WEIGHT);
    if sum_w < SEEN_WEIGHT {
        avg_encoded += probe_unseen(cascade_idx, c.origin_cell + base_cell, alpha,
            world_position, biased_pos, normal) * (1.0 - sum_w / SEEN_WEIGHT);
    }
    // Decode from gamma-5 storage back to linear physical irradiance (3 multiplies).
    let e2 = avg_encoded * avg_encoded;
    return ProbeCascadeSample(e2 * e2 * avg_encoded, true, outer_blend);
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

    for (var c = 0u; c < 4u; c = c + 1u) {
        let sample = probe_sample_cascade(c, world_position, normal);
        if sample.valid {
            result = sample.irradiance;
            if sample.outer_blend > 0.0 {
                var outer = fallback_sky;
                if c + 1u < 4u {
                    let next_sample = probe_sample_cascade(c + 1u, world_position, normal);
                    if next_sample.valid {
                        outer = next_sample.irradiance;
                    }
                }
                result = mix(result, outer, sample.outer_blend);
            }
            break;
        }
    }

    return result;
}
