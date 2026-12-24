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
    let cascade_offset = cascade_idx * dims.x * dims.y * dims.z;

    var sum_irr = vec3<f32>(0.0);
    var sum_w = 0.0;
    var fallback_irr = vec3<f32>(0.0);
    var fallback_w = 0.0;

    let first_cell = c.origin_cell + base_cell;
    let first_slot = vec3<u32>(
        probe_rem_euclid(first_cell.x, i32(dims.x)),
        probe_rem_euclid(first_cell.y, i32(dims.y)),
        probe_rem_euclid(first_cell.z, i32(dims.z)),
    );
    let next_slot = select(first_slot + 1u, vec3<u32>(0u), first_slot + 1u == dims);
    let normal_oct = probe_oct_encode(normal);
    for (var i = 0u; i < 8u; i = i + 1u) {
        let off = vec3<i32>(i32(i & 1u), i32((i >> 1u) & 1u), i32((i >> 2u) & 1u));
        let wc = first_cell + off;
        let sc = select(first_slot, next_slot, off == vec3<i32>(1));
        let probe_idx = cascade_offset + (sc.y * dims.z + sc.z) * dims.x + sc.x;
        let st = probe_states[probe_idx];
        if (st.state & 0xffu) != PROBE_STATE_ACTIVE {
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
        let dist = length(from_probe);
        var cheb_linear = 1.0;
        var w_vis = 1.0;
        if dist > 1e-4 {
            let dir_from_probe = from_probe / dist;
            let dist_uv = probe_atlas_uv(sc, dims, probe_oct_encode(dir_from_probe), PROBE_DIST_INTERIOR, PROBE_DIST_TILE);
            let moments = textureSampleLevel(
                probe_distance_atlas,
                probe_sampler,
                dist_uv,
                i32(cascade_idx),
                0.0,
            ).rg;
            if dist > moments.x {
                let s2 = spacing * spacing;
                // Bound variance: floor prevents indoor concave-corner self-occlusion from
                // 10x10 octahedral blurring; ceiling prevents outdoor sky/roof discontinuities
                // from inflating variance and defeating Chebyshev across roofs and walls.
                let variance = clamp(moments.y - moments.x * moments.x, 0.015 * s2, 0.05 * s2);
                let diff = dist - moments.x;
                cheb_linear = variance / (variance + diff * diff);
                w_vis = cheb_linear * cheb_linear * cheb_linear;
                // Majercik 2019 crush threshold: drive tiny occluded weights to zero.
                if w_vis < 0.2 {
                    w_vis = w_vis * (w_vis * w_vis) / 0.04;
                }
            }
        }

        let w = w_tri * w_facing * w_vis;
        let w_fb = w_tri * w_facing * cheb_linear;
        if w <= 1e-6 && w_fb <= 0.02 {
            continue;
        }

        let irr_uv = probe_atlas_uv(sc, dims, normal_oct, PROBE_IRR_INTERIOR, PROBE_IRR_TILE);
        let encoded = max(
            textureSampleLevel(
                probe_irradiance_atlas,
                probe_sampler,
                irr_uv,
                i32(cascade_idx),
                0.0,
            ).rgb,
            vec3<f32>(0.0),
        );

        if w_fb > 1e-6 {
            fallback_irr += encoded * w_fb;
            fallback_w += w_fb;
        }
        if w <= 1e-6 {
            continue;
        }

        sum_irr += encoded * w;
        sum_w += w;
    }

    var avg_encoded: vec3<f32>;
    if sum_w > 1e-5 {
        avg_encoded = sum_irr / sum_w;
    } else if fallback_w > 1e-6 {
        // Keep tight concave corners inside this cascade instead of falling through
        // to coarser outdoor cascades or open sky.
        avg_encoded = fallback_irr / fallback_w;
    } else {
        return ProbeCascadeSample(vec3<f32>(0.0), false, 1.0);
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
    let fill_alpha = probe_config.params.x;
    if fill_alpha <= 0.0 {
        return fallback_sky;
    }

    var result = fallback_sky;
    var found = false;
    // How much of the next cascade shows at the edge of the first that holds the point.
    var outer_share = 0.0;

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
    result = mix(result, fallback_sky, outer_share);

    if !found {
        return fallback_sky;
    }
    return mix(fallback_sky, result, fill_alpha);
}
