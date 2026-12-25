// Blend what a step's rays found into the light and the distances of its probes, and move probes out
// of solids (Majercik 2021). The atlas can't be read and written at once, so the texels wait in two
// arrays for the write pass: 36 of light and 100 distances for each probe of the step.
const PROBE_STATE_NEW: u32 = 0u;
const PROBE_STATE_ACTIVE: u32 = 1u;
const PROBE_STATE_INACTIVE: u32 = 2u;
// Moves after which a probe keeps its mean. One in a gap too tight to clear never stops moving,
// and would otherwise show a new 64-ray sample every update.
const RESTARTING_MOVES: u32 = 4u;
// How the light a probe's rays see tells that something changed. Each sample is measured in the
// spread of the probe's samples, with itself among them and never less than NOISE_FLOOR of what it
// sees. What keeps to one side of the mean past SLACK adds up as evidence. A change is found where a
// probe and the four beside it have more than CHANGED between them. An opened door shows in all of
// them at once. A ray that happens on a small bright place shows in one, which is not enough, and
// widens that probe's spread for the next.
const NOISE_FLOOR: f32 = 0.025;
const SLACK: f32 = 0.75;
const CHANGED: f32 = 11.0;
const OWN_EVIDENCE: f32 = 1.0;
// Updates for which a probe then follows the change, and how much of each new sample it takes: from
// the first share down to the last. Light goes on from wall to wall for longer than the change.
const FOLLOWING_UPDATES: f32 = 12.0;
const FOLLOWING_FIRST: f32 = 0.65;
const FOLLOWING_STEP: f32 = 0.05;
const FOLLOWING_LAST: f32 = 0.3;
const FOLLOWING_AGE: u32 = 3u;
const LIGHT_TEXELS: u32 = PROBE_LIGHT_SIDE * PROBE_LIGHT_SIDE;
const DISTANCE_TEXELS: u32 = PROBE_DISTANCE_SIDE * PROBE_DISTANCE_SIDE;
const PI: f32 = 3.14159265359;

@group(0) @binding(0) var<uniform> probe_config: ProbeVolumeConfig;
@group(0) @binding(1) var<storage, read_write> probe_states: array<ProbeState>;
@group(0) @binding(2) var<storage, read> ray_requests: array<RayBatchRequest>;
@group(0) @binding(3) var<storage, read> ray_results: array<RayBatchResult>;
@group(0) @binding(4) var probe_atlas: texture_2d_array<f32>;
@group(0) @binding(5) var<storage, read_write> staged_irr: array<vec4<f32>>;
@group(0) @binding(6) var<storage, read_write> staged_dist: array<f32>;

var<workgroup> shared_dir: array<vec3<f32>, PROBE_RAYS>;
var<workgroup> shared_rad: array<vec3<f32>, PROBE_RAYS>;
var<workgroup> shared_dist: array<f32, PROBE_RAYS>;
var<workgroup> shared_kind: array<u32, PROBE_RAYS>;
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

// What the atlas holds at a texel inside a probe's tile, counted without its border.
fn held_light(probe_idx: u32, texel: vec2<u32>) -> vec4<f32> {
    let at = probe_light_tile(probe_idx % PROBES_IN_CASCADE) + texel + vec2<u32>(1u);
    return textureLoad(probe_atlas, at, i32(probe_idx / PROBES_IN_CASCADE), 0);
}

fn held_distance(probe_idx: u32, texel: vec2<u32>) -> f32 {
    let probe = probe_idx % PROBES_IN_CASCADE;
    let at = probe_distance_tile(probe) + texel + vec2<u32>(1u);
    return textureLoad(probe_atlas, at, i32(probe_idx / PROBES_IN_CASCADE), 0)[probe_distance_channel(probe)];
}

fn rem_euclid_i32(a: i32, b: i32) -> i32 {
    let r = a % b;
    return select(r + b, r, r >= 0);
}

// The evidence of the four probes beside one at its own height, a rise above nothing and a fall
// below. A step updates none of the four with the one, so this never depends on which runs first.
fn evidence_beside(cascade_idx: u32, storage: vec3<u32>) -> f32 {
    let dims = vec3<i32>(PROBE_GRID);
    let at = vec3<i32>(storage);
    let origin = probe_config.cascades[cascade_idx].origin_cell;
    let cell = vec2<i32>(rem_euclid_i32(at.x - origin.x, dims.x), rem_euclid_i32(at.z - origin.z, dims.z));
    var sum = 0.0;
    for (var i = 0; i < 4; i = i + 1) {
        let one = 1 - 2 * (i & 1);
        let step = select(vec2<i32>(0, one), vec2<i32>(one, 0), i < 2);
        if any(cell + step < vec2<i32>(0)) || any(cell + step >= dims.xz) {
            continue;
        }
        let x = (at.x + step.x + dims.x) % dims.x;
        let z = (at.z + step.y + dims.z) % dims.z;
        let beside = probe_states[((i32(cascade_idx) * dims.y + at.y) * dims.z + z) * dims.x + x];
        sum += select(0.0, beside.seen.z, (beside.state & 0xffu) == PROBE_STATE_ACTIVE);
    }
    return sum;
}

// Hand a settled probe's own light to the write pass, which writes every probe of the step.
fn keep(slot: u32, tid: u32, probe_idx: u32) {
    if tid < LIGHT_TEXELS {
        let texel = vec2<u32>(tid % PROBE_LIGHT_SIDE, tid / PROBE_LIGHT_SIDE);
        staged_irr[slot * LIGHT_TEXELS + tid] = held_light(probe_idx, texel);
    }
    for (var t = tid; t < DISTANCE_TEXELS; t = t + 64u) {
        let texel = vec2<u32>(t % PROBE_DISTANCE_SIDE, t / PROBE_DISTANCE_SIDE);
        staged_dist[slot * DISTANCE_TEXELS + t] = held_distance(probe_idx, texel);
    }
}

// One thread for each ray that a probe may have.
@compute @workgroup_size(PROBE_RAYS, 1, 1)
fn main(
    @builtin(workgroup_id) wgid: vec3<u32>,
    @builtin(local_invocation_index) tid: u32,
) {
    let slot = wgid.x;
    if slot >= probe_config.schedule.z {
        return;
    }

    let rays = probe_config.rays;
    let base_ray = slot * rays;
    let req0 = ray_requests[base_ray];
    let probe_idx = req0.flags;

    let dims = PROBE_GRID;
    let cascade_idx = probe_idx / PROBES_IN_CASCADE;
    let local_idx = probe_idx - cascade_idx * PROBES_IN_CASCADE;
    let sx = local_idx % dims.x;
    let yz = local_idx / dims.x;
    let sz = yz % dims.z;
    let sy = yz / dims.z;
    let spacing = probe_config.cascades[cascade_idx].spacing;

    if tid < rays {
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
    // (age 0..32 -> h = age/(age+1), at most the hysteresis).
    if tid == 0u {
        var st = probe_states[probe_idx];
        let prev_kind = st.state & 0xffu;
        let was_new = prev_kind == PROBE_STATE_NEW;
        let prev_age = select((st.state >> 8u) & 0xffu, 0u, was_new);
        let prev_moves = select((st.state >> 16u) & 0xffu, 0u, was_new);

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

        for (var r = 0u; r < rays; r = r + 1u) {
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
        let quarter = rays / 4u;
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
        let age = select(prev_age, 0u, came_out || cascade_idx >= probe_config.anew_from);
        var keeps = min(f32(age) / f32(age + 1u), probe_config.hysteresis);

        // Follow a change: a door opened, a lamp lit, a crowd gone by. The light is averaged before it
        // is encoded, so the two rays that see out through a door count for what they bring.
        let sample = encoded_light(light / max(lit_rays, 1.0));
        var averaged = age + 1u;
        if age == 0u {
            st.seen = vec4<f32>(sample, 0.01 * sample * sample, 0.0, 0.0);
        } else if !inside {
            let mean = st.seen.x;
            let away = sample - mean;
            let variance = mix(away * away, st.seen.y, min(f32(age) / f32(age + 1u), 0.95));
            let noise = sqrt(variance) + NOISE_FLOOR * max(mean, sample) + 1e-5;
            let side = select(sign(st.seen.z), sign(away), st.seen.z == 0.0);
            let evidence = max(abs(st.seen.z) + side * away / noise - SLACK, 0.0);
            var following = st.seen.w;
            if evidence > OWN_EVIDENCE
                && evidence + side * evidence_beside(cascade_idx, vec3<u32>(sx, sy, sz)) > CHANGED {
                following = select(max(following, 0.5 * FOLLOWING_UPDATES), FOLLOWING_UPDATES, following == 0.0);
            }
            if following > 0.0 {
                let since = FOLLOWING_UPDATES - following;
                keeps = 1.0 - max(FOLLOWING_FIRST - FOLLOWING_STEP * since, FOLLOWING_LAST);
                following -= 1.0;
                averaged = min(age, FOLLOWING_AGE);
            }
            st.seen = vec4<f32>(mix(sample, mean, keeps), variance, side * evidence, following);
        }
        shared_hysteresis = select(keeps, 1.0, inside);

        // The mean describes one place, so a probe that moves starts another. One that followed a
        // change goes on from the few samples its mean then holds.
        let restart = moved && prev_moves < RESTARTING_MOVES;
        let next_age = select(select(min(averaged, 32u), prev_age, inside), 0u, restart);
        let next_moves = min(prev_moves + u32(moved), RESTARTING_MOVES);
        let next_kind = select(PROBE_STATE_ACTIVE, PROBE_STATE_INACTIVE, inside);
        st.state = next_kind | (next_age << 8u) | (next_moves << 16u);
        probe_states[probe_idx] = st;
    }
    workgroupBarrier();

    let base_hysteresis = shared_hysteresis;

    // Threads 0..36: integrate 6x6 interior irradiance texels.
    if tid < LIGHT_TEXELS {
        let texel = vec2<u32>(tid % PROBE_LIGHT_SIDE, tid / PROBE_LIGHT_SIDE);
        let oct = ((vec2<f32>(texel) + vec2<f32>(0.5)) / f32(PROBE_LIGHT_SIDE)) * 2.0 - vec2<f32>(1.0);
        let texel_dir = oct_decode(oct);

        var sum_rad = vec3<f32>(0.0);
        var sum_w = 0.0;
        for (var r = 0u; r < rays; r = r + 1u) {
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

        let blended = mix(encoded_new, held_light(probe_idx, texel).rgb, base_hysteresis);
        staged_irr[slot * LIGHT_TEXELS + tid] = vec4<f32>(blended, 1.0);
    }

    // Threads 0..63 looping over 10x10 = 100 interior distance texels. The mean is of nearness, so a
    // direction that skims the edge of a roof counts as blocked and the sky past the edge does not
    // light the room below.
    let max_dist = spacing * 1.15;
    for (var t = tid; t < DISTANCE_TEXELS; t = t + 64u) {
        let texel = vec2<u32>(t % PROBE_DISTANCE_SIDE, t / PROBE_DISTANCE_SIDE);
        let oct = ((vec2<f32>(texel) + vec2<f32>(0.5)) / f32(PROBE_DISTANCE_SIDE)) * 2.0 - vec2<f32>(1.0);
        let texel_dir = oct_decode(oct);

        var sum_near = 0.0;
        var sum_w = 0.0;
        for (var r = 0u; r < rays; r = r + 1u) {
            let d = min(shared_dist[r], max_dist) * select(1.0, 0.2, shared_kind[r] == 2u);
            let cos_w = max(dot(texel_dir, shared_dir[r]), 0.0);
            let w = pow(cos_w, 64.0);
            sum_near += w / max(d, 1e-3);
            sum_w += w;
        }
        let distance = select(max_dist, sum_w / sum_near, sum_w > 1e-6);
        staged_dist[slot * DISTANCE_TEXELS + t] = mix(distance, held_distance(probe_idx, texel), base_hysteresis);
    }
}
