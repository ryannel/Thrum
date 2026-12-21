// LIGHTING WP2: Probe volume blend and relocation pass.
//
// Integrates traced RayBatchResult records into the updated probes' irradiance and
// distance moments, relocates probes out of geometry (Majercik 2021), and writes
// the blended interior texels to a compact staging buffer so the write pass can
// commit interior + octahedral wrap borders cleanly into the atlases.

struct ProbeCascade {
    origin_cell: vec3<i32>,
    spacing: f32,
    prev_origin_cell: vec3<i32>,
    reset: u32,
}

struct ProbeVolumeConfig {
    cascades: array<ProbeCascade, 4>,
    dims_frame: vec4<u32>,
    schedule: vec4<u32>,
    params: vec4<f32>,
    ray_rot_x: vec4<f32>,
    ray_rot_y: vec4<f32>,
    ray_rot_z: vec4<f32>,
}

struct ProbeState {
    offset: vec3<f32>,
    state: u32,
}

struct RayBatchRequest {
    origin: vec3<f32>,
    reach: f32,
    direction: vec3<f32>,
    flags: u32,
}

struct RayBatchResult {
    radiance: vec3<f32>,
    distance: f32,
    hit_kind: u32,
    _pad0: u32,
    _pad1: u32,
    _pad2: u32,
}

// Per-updated-probe staging record:
//   probe_idx (u32), 36 irradiance vec4s (6x6), 100 distance vec2s (10x10).
// Stored in two flat arrays for compact alignment.
const PROBE_STATE_NEW: u32 = 0u;
const PROBE_STATE_ACTIVE: u32 = 1u;
const PROBE_STATE_INACTIVE: u32 = 2u;
const IRR_INTERIOR: u32 = 6u;
const IRR_TILE: u32 = 8u;
const DIST_INTERIOR: u32 = 10u;
const DIST_TILE: u32 = 12u;
const PI: f32 = 3.14159265359;

@group(0) @binding(0) var<uniform> probe_config: ProbeVolumeConfig;
@group(0) @binding(1) var<storage, read_write> probe_states: array<ProbeState>;
@group(0) @binding(2) var<storage, read> ray_requests: array<RayBatchRequest>;
@group(0) @binding(3) var<storage, read> ray_results: array<RayBatchResult>;
@group(0) @binding(4) var probe_irradiance_in: texture_2d_array<f32>;
@group(0) @binding(5) var probe_distance_in: texture_2d_array<f32>;
@group(0) @binding(6) var<storage, read_write> staged_irr: array<vec4<f32>>;
@group(0) @binding(7) var<storage, read_write> staged_dist: array<vec2<f32>>;

var<workgroup> shared_dir: array<vec3<f32>, 64>;
var<workgroup> shared_rad: array<vec3<f32>, 64>;
var<workgroup> shared_dist: array<f32, 64>;
var<workgroup> shared_kind: array<u32, 64>;
var<workgroup> shared_was_new: u32;

fn oct_decode(oct: vec2<f32>) -> vec3<f32> {
    var v = vec3<f32>(oct.x, oct.y, 1.0 - abs(oct.x) - abs(oct.y));
    if v.z < 0.0 {
        let sx = select(-1.0, 1.0, v.x >= 0.0);
        let sy = select(-1.0, 1.0, v.y >= 0.0);
        v.x = (1.0 - abs(oct.y)) * sx;
        v.y = (1.0 - abs(oct.x)) * sy;
    }
    return normalize(v);
}

@compute @workgroup_size(64, 1, 1)
fn main(
    @builtin(workgroup_id) wgid: vec3<u32>,
    @builtin(local_invocation_index) tid: u32,
) {
    let slot = wgid.x;
    if slot >= probe_config.schedule.z {
        return;
    }

    let rays_per_probe = min(probe_config.schedule.x, 64u);
    let base_ray = slot * probe_config.schedule.x;
    let req0 = ray_requests[base_ray];
    let probe_idx = req0.flags;

    let dims = probe_config.dims_frame.xyz;
    let probes_per_cascade = dims.x * dims.y * dims.z;
    let cascade_idx = probe_idx / probes_per_cascade;
    let local_idx = probe_idx - cascade_idx * probes_per_cascade;
    let sx = local_idx % dims.x;
    let yz = local_idx / dims.x;
    let sz = yz % dims.z;
    let sy = yz / dims.z;
    let spacing = probe_config.cascades[cascade_idx].spacing;

    if tid < rays_per_probe {
        let req = ray_requests[base_ray + tid];
        let res = ray_results[base_ray + tid];
        shared_dir[tid] = req.direction;
        shared_rad[tid] = res.radiance;
        shared_dist[tid] = res.distance;
        shared_kind[tid] = res.hit_kind;
    }
    if tid == 0u {
        shared_was_new = u32(probe_states[probe_idx].state == PROBE_STATE_NEW);
    }
    workgroupBarrier();

    // Thread 0: Majercik 2021 probe relocation and active/inactive classification.
    if tid == 0u {
        var st = probe_states[probe_idx];
        var backfaces = 0u;
        var closest_back_dist = 1e9;
        var closest_back_dir = vec3<f32>(0.0);
        var closest_front_dist = 1e9;
        var closest_front_dir = vec3<f32>(0.0);
        var farthest_front_dist = 0.0;
        var farthest_front_dir = vec3<f32>(0.0);

        for (var r = 0u; r < rays_per_probe; r = r + 1u) {
            let kind = shared_kind[r];
            let d = shared_dist[r];
            let dir = shared_dir[r];
            if kind == 2u {
                backfaces = backfaces + 1u;
                if d < closest_back_dist {
                    closest_back_dist = d;
                    closest_back_dir = dir;
                }
            } else {
                if d < closest_front_dist {
                    closest_front_dist = d;
                    closest_front_dir = dir;
                }
                if d > farthest_front_dist {
                    farthest_front_dist = d;
                    farthest_front_dir = dir;
                }
            }
        }

        let min_front = 0.15 * spacing;
        let max_offset = 0.45 * spacing;
        let backface_ratio = f32(backfaces) / f32(max(rays_per_probe, 1u));
        var next_offset = st.offset;

        if backface_ratio > 0.25 && closest_back_dist < 1e8 {
            // Move out through the nearest backface into open space.
            let candidate = st.offset + closest_back_dir * (closest_back_dist + min_front);
            if all(abs(candidate) <= vec3<f32>(max_offset)) {
                next_offset = candidate;
            }
        } else if closest_front_dist < min_front && farthest_front_dist > min_front {
            if dot(closest_front_dir, farthest_front_dir) <= 0.0 {
                let push = min(min_front - closest_front_dist, 0.25 * spacing);
                let candidate = st.offset + farthest_front_dir * push;
                if all(abs(candidate) <= vec3<f32>(max_offset)) {
                    next_offset = candidate;
                }
            }
        }

        st.offset = clamp(next_offset, vec3<f32>(-max_offset), vec3<f32>(max_offset));
        st.state = select(PROBE_STATE_ACTIVE, PROBE_STATE_INACTIVE, backface_ratio > 0.25);
        probe_states[probe_idx] = st;
    }

    let was_new = shared_was_new != 0u;
    let base_hysteresis = select(probe_config.params.w, 0.0, was_new);

    // Threads 0..36: integrate 6x6 interior irradiance texels.
    if tid < IRR_INTERIOR * IRR_INTERIOR {
        let lx = tid % IRR_INTERIOR;
        let ly = tid / IRR_INTERIOR;
        let oct = ((vec2<f32>(f32(lx), f32(ly)) + vec2<f32>(0.5)) / f32(IRR_INTERIOR)) * 2.0 - vec2<f32>(1.0);
        let texel_dir = oct_decode(oct);

        var sum_rad = vec3<f32>(0.0);
        var sum_w = 0.0;
        for (var r = 0u; r < rays_per_probe; r = r + 1u) {
            if shared_kind[r] == 2u {
                continue;
            }
            let w = max(dot(texel_dir, shared_dir[r]), 0.0);
            sum_rad += shared_rad[r] * w;
            sum_w += w;
        }
        let new_irr = select(vec3<f32>(0.0), PI * sum_rad / sum_w, sum_w > 1e-4);
        // Majercik 2019 perceptual gamma-5 encoding suppresses bright outdoor leaks
        // across thin walls when blended with dark indoor probes.
        let encoded_new = pow(max(new_irr, vec3<f32>(0.0)), vec3<f32>(0.2));

        let tile_origin = vec2<i32>(
            i32(sx * IRR_TILE + 1u + lx),
            i32((sy * dims.z + sz) * IRR_TILE + 1u + ly),
        );
        let encoded_old = textureLoad(probe_irradiance_in, tile_origin, i32(cascade_idx), 0).rgb;

        var h = base_hysteresis;
        if !was_new {
            let delta = max(
                abs(encoded_new.r - encoded_old.r),
                max(abs(encoded_new.g - encoded_old.g), abs(encoded_new.b - encoded_old.b)),
            );
            let scale = max(max(encoded_old.r, max(encoded_old.g, encoded_old.b)), 0.15);
            let rel = delta / scale;
            // In gamma-5 space, rel > 0.08 represents a >45% linear irradiance change
            // (e.g. moving Sun), so drop hysteresis quickly while keeping rest rock-steady.
            if rel > 0.08 {
                h = max(0.25, h - (rel - 0.08) * 3.0);
            }
        }
        let blended = mix(encoded_new, encoded_old, h);
        staged_irr[slot * (IRR_INTERIOR * IRR_INTERIOR) + tid] = vec4<f32>(blended, 1.0);
    }

    // Threads 0..63 looping over 10x10 = 100 interior distance texels.
    let max_dist = spacing * 1.5;
    for (var t = tid; t < DIST_INTERIOR * DIST_INTERIOR; t = t + 64u) {
        let lx = t % DIST_INTERIOR;
        let ly = t / DIST_INTERIOR;
        let oct = ((vec2<f32>(f32(lx), f32(ly)) + vec2<f32>(0.5)) / f32(DIST_INTERIOR)) * 2.0 - vec2<f32>(1.0);
        let texel_dir = oct_decode(oct);

        var sum_d = 0.0;
        var sum_d2 = 0.0;
        var sum_w = 0.0;
        for (var r = 0u; r < rays_per_probe; r = r + 1u) {
            let d = select(min(shared_dist[r], max_dist), 0.0, shared_kind[r] == 2u);
            let cos_w = max(dot(texel_dir, shared_dir[r]), 0.0);
            let w = pow(cos_w, 32.0);
            sum_d += d * w;
            sum_d2 += (d * d) * w;
            sum_w += w;
        }
        let new_moments = select(
            vec2<f32>(max_dist, max_dist * max_dist),
            vec2<f32>(sum_d / sum_w, sum_d2 / sum_w),
            sum_w > 1e-6,
        );
        let tile_origin = vec2<i32>(
            i32(sx * DIST_TILE + 1u + lx),
            i32((sy * dims.z + sz) * DIST_TILE + 1u + ly),
        );
        let old_moments = textureLoad(probe_distance_in, tile_origin, i32(cascade_idx), 0).rg;
        let blended = mix(new_moments, old_moments, base_hysteresis);
        staged_dist[slot * (DIST_INTERIOR * DIST_INTERIOR) + t] = blended;
    }
}
