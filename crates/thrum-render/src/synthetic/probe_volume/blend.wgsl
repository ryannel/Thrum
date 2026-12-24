// LIGHTING WP2: Probe volume blend and relocation pass.
//
// Integrates traced RayBatchResult records into the updated probes' irradiance and
// distances, relocates probes out of geometry (Majercik 2021), and writes
// the blended interior texels to a compact staging buffer so the write pass can
// commit interior + octahedral wrap borders cleanly into the atlases.

// Per-updated-probe staging record:
//   probe_idx (u32), 36 irradiance vec4s (6x6), 100 distances (10x10).
// Stored in two flat arrays for compact alignment.
const PROBE_STATE_NEW: u32 = 0u;
const PROBE_STATE_ACTIVE: u32 = 1u;
const PROBE_STATE_INACTIVE: u32 = 2u;
// Moves after which a probe keeps its mean. One in a gap too tight to clear never stops moving,
// and would otherwise show a new 64-ray sample every update.
const RESTARTING_MOVES: u32 = 4u;
// How the light a probe's rays see tells that something changed. Each sample is measured in the
// probe's own noise, never taken for less than NOISE_FLOOR of what it sees, and what keeps to one
// side past SLACK adds up. A lasting shift of two deviations is found in a few updates, and one as
// large as an opened door in the first.
const NOISE_FLOOR: f32 = 0.025;
const SLACK: f32 = 0.75;
const CHANGED: f32 = 6.0;
// Updates for which a probe follows a change. It drops most of its old mean at the first and less
// at each after it.
const FOLLOWING_UPDATES: u32 = 8u;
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
@group(0) @binding(7) var<storage, read_write> staged_dist: array<f32>;

var<workgroup> shared_dir: array<vec3<f32>, 64>;
var<workgroup> shared_rad: array<vec3<f32>, 64>;
var<workgroup> shared_dist: array<f32, 64>;
var<workgroup> shared_kind: array<u32, 64>;
var<workgroup> shared_hysteresis: f32;
var<workgroup> shared_skip: u32;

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

fn encoded_light(radiance: vec3<f32>) -> f32 {
    return pow(max(dot(radiance, vec3<f32>(0.2126, 0.7152, 0.0722)), 0.0), 0.2);
}

// The corner of a probe's tile in an atlas whose tiles are `side` across.
fn tile_corner(probe_idx: u32, side: u32) -> vec3<i32> {
    let dims = probe_config.dims_frame.xyz;
    let per_cascade = dims.x * dims.y * dims.z;
    let local = probe_idx % per_cascade;
    return vec3<i32>(i32((local % dims.x) * side), i32((local / dims.x) * side), i32(probe_idx / per_cascade));
}

// Hand a settled probe's own light to the write pass, which writes every probe of the step.
fn keep(slot: u32, tid: u32, probe_idx: u32) {
    if tid < IRR_INTERIOR * IRR_INTERIOR {
        let corner = tile_corner(probe_idx, IRR_TILE);
        let texel = corner.xy + vec2<i32>(i32(1u + tid % IRR_INTERIOR), i32(1u + tid / IRR_INTERIOR));
        staged_irr[slot * (IRR_INTERIOR * IRR_INTERIOR) + tid] = textureLoad(probe_irradiance_in, texel, corner.z, 0);
    }
    for (var t = tid; t < DIST_INTERIOR * DIST_INTERIOR; t = t + 64u) {
        let corner = tile_corner(probe_idx, DIST_TILE);
        let texel = corner.xy + vec2<i32>(i32(1u + t % DIST_INTERIOR), i32(1u + t / DIST_INTERIOR));
        staged_dist[slot * (DIST_INTERIOR * DIST_INTERIOR) + t] = textureLoad(probe_distance_in, texel, corner.z, 0).r;
    }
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
    if tid == 0u { shared_skip = u32(req0.reach <= 0.0); }
    if workgroupUniformLoad(&shared_skip) != 0u {
        keep(slot, tid, probe_idx);
        return;
    }

    // Thread 0: Majercik 2021 probe relocation, active/inactive classification,
    // outer-cascade seeding for newly entered cells, and running-mean warmup
    // (age 0..32 -> h = age/(age+1) capped at params.w).
    if tid == 0u {
        var st = probe_states[probe_idx];
        let prev_kind = st.state & 0xffu;
        let was_new = prev_kind == PROBE_STATE_NEW;
        let prev_age = select((st.state >> 8u) & 0xffu, 0u, was_new);
        let prev_moves = select((st.state >> 16u) & 0xffu, 0u, was_new);
        var following = select(st.state >> 24u, 0u, was_new);

        var backfaces = 0u;
        var sheets = 0u;
        var escapes = 0u;
        var closest_back_dist = 1e9;
        var closest_back_dir = vec3<f32>(0.0);
        var closest_front_dist = 1e9;
        var closest_front_dir = vec3<f32>(0.0);
        var farthest_front_dist = 0.0;
        var farthest_front_dir = vec3<f32>(0.0);
        var light = vec3<f32>(0.0);
        var lit_rays = 0.0;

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
                sheets += u32(kind == 3u);
                escapes += u32(kind == 0u);
                light += shared_rad[r];
                lit_rays += 1.0;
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
        // Behind a sheet is outside only where the rays also leave the scene, as they do under the
        // ground. A ceiling of one plane closes the room that is behind it.
        let quarter = rays_per_probe / 4u;
        let inside = backfaces > quarter || (backfaces + sheets > quarter && escapes > quarter);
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

        // A probe that stood in a solid until now holds the light of another time.
        let came_out = prev_kind == PROBE_STATE_INACTIVE && !inside;
        // A new mean averages its first samples with equal weights, instead of keeping most of its
        // first noisy one. A fill step that only passes light on starts again each time. Rays from
        // inside geometry see black that lights nothing, so they never enter the mean.
        let age = select(prev_age, 0u, came_out || probe_config.params.x == 1.0);
        var keeps = min(f32(age) / f32(age + 1u), probe_config.params.w);

        // Follow a change: a door opened, a lamp lit, a crowd gone by. The light is averaged before it
        // is encoded, so the two rays that see out through a door count for what they bring.
        let sample = encoded_light(light / max(lit_rays, 1.0));
        if !inside {
            if age == 0u {
                st.seen = vec4<f32>(sample, 0.01 * sample * sample, 0.0, 0.0);
                following = 0u;
            } else {
                let away = sample - st.seen.x;
                let noise = sqrt(st.seen.y) + NOISE_FLOOR * max(st.seen.x, sample) + 1e-5;
                let deviations = clamp(away / noise, -8.0, 8.0);
                let rise = max(st.seen.z + deviations - SLACK, 0.0);
                let fall = max(st.seen.w - deviations - SLACK, 0.0);
                if max(rise, fall) > CHANGED {
                    following = FOLLOWING_UPDATES;
                    st.seen = vec4<f32>(sample, st.seen.y, 0.0, 0.0);
                } else {
                    let kept = min(f32(age) / f32(age + 1u), 0.95);
                    st.seen = vec4<f32>(mix(sample, st.seen.x, kept),
                        mix(away * away, st.seen.y, 0.9), rise, fall);
                }
            }
        }
        if following > 0u {
            let since = f32(FOLLOWING_UPDATES - following);
            keeps = min(keeps, (since + 0.5) / (since + 1.5));
            following -= 1u;
        }
        shared_hysteresis = select(keeps, 1.0, inside);

        // The mean describes one place, so a probe that moves starts another. One that followed a
        // change goes on from the few samples its mean then holds.
        let restart = moved && prev_moves < RESTARTING_MOVES;
        let held = select(age, 1u, following > 0u && age > 1u);
        let averaged = select(min(held + 1u, 32u), prev_age, inside);
        let next_age = select(averaged, 0u, restart);
        let next_moves = min(prev_moves + u32(moved), RESTARTING_MOVES);
        let next_kind = select(PROBE_STATE_ACTIVE, PROBE_STATE_INACTIVE, inside);
        st.state = next_kind | (next_age << 8u) | (next_moves << 16u) | (following << 24u);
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

        let blended = mix(encoded_new, encoded_old, base_hysteresis);
        staged_irr[slot * (IRR_INTERIOR * IRR_INTERIOR) + tid] = vec4<f32>(blended, 1.0);
    }

    // Threads 0..63 looping over 10x10 = 100 interior distance texels. The mean is of nearness, so a
    // direction that skims the edge of a roof counts as blocked and the sky past the edge does not
    // light the room below.
    let max_dist = spacing * 1.15;
    for (var t = tid; t < DIST_INTERIOR * DIST_INTERIOR; t = t + 64u) {
        let lx = t % DIST_INTERIOR;
        let ly = t / DIST_INTERIOR;
        let oct = ((vec2<f32>(f32(lx), f32(ly)) + vec2<f32>(0.5)) / f32(DIST_INTERIOR)) * 2.0 - vec2<f32>(1.0);
        let texel_dir = oct_decode(oct);

        var sum_near = 0.0;
        var sum_w = 0.0;
        for (var r = 0u; r < rays_per_probe; r = r + 1u) {
            let d = min(shared_dist[r], max_dist) * select(1.0, 0.2, shared_kind[r] == 2u);
            let cos_w = max(dot(texel_dir, shared_dir[r]), 0.0);
            let w = pow(cos_w, 64.0);
            sum_near += w / max(d, 1e-3);
            sum_w += w;
        }
        let distance = select(max_dist, sum_w / sum_near, sum_w > 1e-6);
        let tile_origin = vec2<i32>(
            i32(sx * DIST_TILE + 1u + lx),
            i32((sy * dims.z + sz) * DIST_TILE + 1u + ly),
        );
        let old = textureLoad(probe_distance_in, tile_origin, i32(cascade_idx), 0).r;
        staged_dist[slot * (DIST_INTERIOR * DIST_INTERIOR) + t] = mix(distance, old, base_hysteresis);
    }
}
