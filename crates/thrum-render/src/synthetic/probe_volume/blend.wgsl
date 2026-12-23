// LIGHTING WP2: Probe volume blend and relocation pass.
//
// Integrates traced RayBatchResult records into the updated probes' irradiance and
// distance moments, relocates probes out of geometry (Majercik 2021), and writes
// the blended interior texels to a compact staging buffer so the write pass can
// commit interior + octahedral wrap borders cleanly into the atlases.

// Per-updated-probe staging record:
//   probe_idx (u32), 36 irradiance vec4s (6x6), 100 distance vec2s (10x10).
// Stored in two flat arrays for compact alignment.
const PROBE_STATE_NEW: u32 = 0u;
const PROBE_STATE_ACTIVE: u32 = 1u;
const PROBE_STATE_INACTIVE: u32 = 2u;
// Moves after which a probe keeps its mean. One in a gap too tight to clear never stops moving,
// and would otherwise show a new 64-ray sample every update.
const RESTARTING_MOVES: u32 = 4u;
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
var<workgroup> shared_hysteresis: f32;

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
    workgroupBarrier();

    // Thread 0: Majercik 2021 probe relocation, active/inactive classification,
    // outer-cascade seeding for newly entered cells, and running-mean warmup
    // (age 0..32 -> h = age/(age+1) capped at params.w).
    if tid == 0u {
        var st = probe_states[probe_idx];
        let prev_kind = st.state & 0xffu;
        let was_new = prev_kind == PROBE_STATE_NEW;
        let prev_age = select((st.state >> 8u) & 0xffu, 0u, was_new);
        let prev_moves = select((st.state >> 16u) & 0xffu, 0u, was_new);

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
        let inside = f32(backfaces) / f32(max(rays_per_probe, 1u)) > 0.25;
        var next_offset = st.offset;

        if inside && closest_back_dist < 1e8 {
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

        next_offset = clamp(next_offset, vec3<f32>(-max_offset), vec3<f32>(max_offset));
        let moved = any(next_offset != st.offset);
        st.offset = next_offset;

        // Pure running-mean warmup: a newly entered probe averages its first 32 updates
        // with exact 1/N weights (0.0, 0.5, 0.67, 0.75, ..., 0.97) instead of jumping
        // straight to 0.97 after its first noisy 64-ray sample. Rays from inside geometry
        // see black that lights nothing, so they never enter the mean.
        let warmup_h = f32(prev_age) / f32(prev_age + 1u);
        shared_hysteresis = select(min(warmup_h, probe_config.params.w), 1.0, inside);

        // The mean describes one place, so a probe that moves starts another.
        let restart = moved && prev_moves < RESTARTING_MOVES;
        let averaged = select(min(prev_age + 1u, 32u), prev_age, inside);
        let next_age = select(averaged, 0u, restart);
        let next_moves = min(prev_moves + u32(moved), RESTARTING_MOVES);
        let next_kind = select(PROBE_STATE_ACTIVE, PROBE_STATE_INACTIVE, inside);
        st.state = next_kind | (next_age << 8u) | (next_moves << 16u);
        probe_states[probe_idx] = st;
    }
    workgroupBarrier();

    let base_hysteresis = shared_hysteresis;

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

        // Pure CPU-scheduled hysteresis (0.97 at rest, lowered only when the Sun moves)
        // keeps dark interiors rock-steady without 64-ray doorway noise tripping resets.
        let blended = mix(encoded_new, encoded_old, base_hysteresis);
        staged_irr[slot * (IRR_INTERIOR * IRR_INTERIOR) + tid] = vec4<f32>(blended, 1.0);
    }

    // Threads 0..63 looping over 10x10 = 100 interior distance texels.
    let max_dist = spacing * 1.15;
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
            let w = pow(cos_w, 64.0);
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
