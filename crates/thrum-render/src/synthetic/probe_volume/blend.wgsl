// Blend what a step's rays found into the light and the distances of its probes, and move probes out
// of solids (Majercik 2021). The atlas can't be read and written at once, so the texels wait in two
// arrays for the write pass: 36 of light and 100 distances for each probe of the step.
// Moves after which a probe keeps its mean. One in a gap too tight to clear never stops moving,
// and would otherwise show a new 64-ray sample every update.
const RESTARTING_MOVES: u32 = 4u;
// The most samples that a mean counts.
const FULL_AGE: u32 = 32u;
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
// Pictures for which a probe then follows the change. Light goes on from wall to wall for longer than the
// change. Meanwhile it is hurried, with an update in nearly every picture, and takes a small share of each
// sample: the first of these at once, and the second when it has followed for FOLLOWING_GROWS pictures. While
// a door opens a crack, one ray in some hundred finds the patch of Sun on the floor, and a sample that has
// one shows as a blob of its own. Each update also evens out half the difference with those beside it. So a
// room brightens with its door in one soft fall.
const FOLLOWING: f32 = 96.0;
const FOLLOWING_GROWS: f32 = 64.0;
const FOLLOWING_SHARE: vec2<f32> = vec2<f32>(0.05, 0.1);
const FOLLOWING_EVENS: f32 = 0.5;
// Where too many follow at once a probe has only its own turns, takes more from each and has fewer samples
// in its mean at the end. More than this of one sample shows as a flicker.
const FOLLOWING_MOST: f32 = 0.3;
const FOLLOWING_AGE: u32 = 3u;
const HURRIED_AGE: u32 = 16u;
// How much of the difference between a probe and those beside it, that see it and that it sees, goes
// into a new sample. 64 rays that seldom meet a small bright patch leave each probe with an error of its
// own, and a wall shows where one probe takes over from the next. Shared, the errors even out, and the
// light still falls as it should over a metre or two. It is the difference alone, so that a light that
// changes everywhere is followed at full pace. A probe with few samples yet takes this part of them
// instead. What they hold is a bounce behind, so the sweeps of a fill that only pass light on share
// nothing: a white room would open half as bright as it stays.
const SHARED: f32 = 1.0;
const SHARED_FIRST: f32 = 0.4;
const FIRST_SAMPLES: u32 = 3u;
// The neighbours in sight that make up the whole of that share.
const SHARED_BY: f32 = 3.0;
// How far short of a neighbour, to the spacing, sight may end and still reach it a little.
const SHARED_SHORT: f32 = 0.15;
// How far a probe stands from the nearest surface, to the spacing. A shorter move than this fifth
// of a step leaves its mean alone.
const CLEAR: f32 = 0.15;
const SAME_PLACE: f32 = 0.05;
// No probe sees further than this, to the spacing: past the furthest place that asks it.
const FURTHEST: f32 = 2.3;
// A place on a surface reads the eight probes round it, so it stands no further than this from each of
// them along any axis, to the spacing. A probe with nothing as near is in the open air.
const READ_FROM: f32 = 1.3;
// The samples that the mean of a probe in the open air has before it waits.
const OPEN_AIR_AGE: u32 = 16u;
// The open space round a direction, to the spacing, at least and at most.
const TIGHTEST: f32 = 0.02;
const WIDEST: f32 = 4.0;
// How much a step that fills a new volume keeps of what a probe sees. Light starts again with each of
// them and the place of a probe does not, and the few rays of one step miss the edges of a roof.
const SIGHT_KEPT: f32 = 0.5;
// And how much each of its own turns leaves of that while it follows a change, as a door that goes.
const SIGHT_FOLLOWING: f32 = 0.3;
// For so many samples what a probe sees is the same kind of mean over time as over its rays, where what
// is near counts for most. Later a plain mean lets it see again soon where a door stood.
const NEW_SIGHT: u32 = 8u;
// What crosses a good part of a cell between two turns of a probe has gone by the time its light is read, and
// left a trail of its colour in every mean it passed. So a ray that meets such a thing brings no light, and its
// kind is then PASSES. A probe close beside the thing, with over an eighth of its rays on it, keeps the light it
// holds. One inside it gives none, but has what it holds again once the thing is gone (PROBE_COVERED). One that
// has more of such things round it than of all else rides in a train with the camera, and takes its light
// like any other.
const PASSING: f32 = 0.75;
const PASSES: u32 = 4u;
// The turns for which a probe is hurried once it sees something move. A door that opens has it looking often
// when the light comes in.
const STIRRED: u32 = 2u;
// A place so many times as bright as what a probe sees on the whole is found by few rays, and each that finds
// it brings much. So it is kept, and the probe aims at it while it follows a change (AIMED_RAYS), as do those
// beside it.
const BRIGHT: f32 = 8.0;
const BRIGHT_REACH: f32 = 64.0;
const LIGHT_TEXELS: u32 = PROBE_LIGHT_SIDE * PROBE_LIGHT_SIDE;
const DISTANCE_TEXELS: u32 = PROBE_DISTANCE_SIDE * PROBE_DISTANCE_SIDE;
const PI: f32 = 3.14159265359;

@group(0) @binding(0) var<uniform> probe_config: ProbeVolumeConfig;
@group(0) @binding(1) var<storage, read_write> probe_states: array<ProbeState>;
@group(0) @binding(2) var<storage, read_write> probe_places: array<u32>;
@group(0) @binding(3) var<storage, read> ray_requests: array<RayBatchRequest>;
@group(0) @binding(4) var<storage, read> ray_results: array<RayBatchResult>;
@group(0) @binding(5) var probe_atlas: texture_2d_array<f32>;
@group(0) @binding(6) var probe_sampler: sampler;
@group(0) @binding(7) var<storage, read_write> staged_irr: array<vec4<f32>>;
@group(0) @binding(8) var<storage, read_write> staged_dist: array<f32>;

var<workgroup> shared_dir: array<vec3<f32>, PROBE_RAYS>;
var<workgroup> shared_rad: array<vec3<f32>, PROBE_RAYS>;
var<workgroup> shared_dist: array<f32, PROBE_RAYS>;
var<workgroup> shared_kind: array<u32, PROBE_RAYS>;
var<workgroup> shared_met: array<u32, PROBE_RAYS>;
var<workgroup> shared_weight: array<f32, PROBE_RAYS>;
var<workgroup> shared_hysteresis: f32;
var<workgroup> shared_sight_kept: f32;
var<workgroup> shared_new_sight: bool;
var<workgroup> shared_skip: u32;
var<workgroup> shared_young: bool;
var<workgroup> shared_gain: f32;
var<workgroup> shared_evens: f32;
var<workgroup> shared_beside: array<Beside, 6>;
// What the rays met that moves: the bits that say something does, how many met a thing that passes by, and how
// many of those met it from within.
var<workgroup> shared_stirs: atomic<u32>;
var<workgroup> shared_passing: atomic<u32>;
var<workgroup> shared_within: atomic<u32>;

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

// One of the six probes beside one, and how much of the light they share it gives.
struct Beside {
    probe: u32,
    share: f32,
}

// How far the step's rays see in a direction. Nearness counts by its cube, so that a place in the
// corner of two walls is as near as the nearer one, and a direction that skims the edge of a roof
// counts as blocked: the sky past the edge does not light the room below. The half as many rays of a sweep
// that only passes light on leave wider gaps, in which such an edge would be missed. So more of them count
// for a direction there, and what is near counts for more. What passes by counts here, or a probe beside a
// train would see through its wall and light it with the day.
fn rays_see(direction: vec3<f32>, rays: u32, furthest: f32) -> f32 {
    let few = rays < PROBE_RAYS;
    var nearness = 0.0;
    var weight = 0.0;
    for (var r = 0u; r < rays; r = r + 1u) {
        let back = (shared_met[r] & 0xffu) == 2u;
        let d = max(min(shared_dist[r], furthest) * select(1.0, 0.2, back), 1e-3);
        // To the power of 64, or of 32.
        var w = max(dot(direction, shared_dir[r]), 0.0);
        w *= w;
        w *= w;
        w *= w;
        w *= w;
        w *= w;
        w = select(w * w, w, few) * shared_weight[r];
        let cube = d * d * d;
        nearness += w / select(cube, cube * d * d, few);
        weight += w;
    }
    return select(furthest, pow(weight / nearness, select(1.0 / 3.0, 0.2, few)), weight > 1e-6);
}

// What each neighbour gives, by how well the two see each other. One above or below is updated by the
// same step, so what it was before comes from what it asked for.
fn share_with(probe_idx: u32, position: vec3<f32>, held: bool, rays: u32) {
    let cascade_idx = probe_idx / PROBES_IN_CASCADE;
    let spacing = probe_config.cascades[cascade_idx].spacing;
    var sum = 0.0;
    for (var i = 0u; i < 6u; i = i + 1u) {
        shared_beside[i] = Beside(0u, 0.0);
        let probe = probe_beside(probe_idx, i);
        if probe < 0 || rays < PROBE_RAYS {
            continue;
        }
        let other = u32(probe);
        var state = probe_states[other].state;
        var at = vec3<f32>(0.0);
        if probe_in_turn(other) {
            let asked = ray_requests[other / probe_config.schedule.y * rays];
            state = asked.flags >> 16u;
            at = asked.origin;
        } else {
            at = (vec3<f32>(probe_cell(other)) + vec3<f32>(0.5)) * spacing + probe_states[other].offset;
        }
        if (state & 0xffu) != PROBE_STATE_ACTIVE || ((state >> 8u) & 0xffu) == 0u {
            continue;
        }
        let across = at - position;
        let apart = length(across);
        let way = across / apart;
        var sees = 0.0;
        if held {
            sees = probe_sees(cascade_idx, probe_idx % PROBES_IN_CASCADE, way);
        } else {
            sees = rays_see(way, rays, FURTHEST * spacing);
        }
        let short = apart - min(sees, probe_sees(cascade_idx, other % PROBES_IN_CASCADE, -way));
        let weight = clamp(1.0 - max(short, 0.0) / (SHARED_SHORT * spacing), 0.0, 1.0);
        shared_beside[i] = Beside(other, weight);
        sum += weight;
    }
    let share = min(sum / SHARED_BY, 1.0) / max(sum, 1e-6);
    for (var i = 0u; i < 6u; i = i + 1u) {
        shared_beside[i].share *= share;
    }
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
    if slot >= probe_config.schedule.z + probes_hurried(probe_config) {
        return;
    }
    let hurried = slot >= probe_config.schedule.z;

    let rays = probe_config.rays;
    let base_ray = slot * rays;
    let req0 = ray_requests[base_ray];
    let probe_idx = req0.flags & 0xffffu;

    let cascade_idx = probe_idx / PROBES_IN_CASCADE;
    let spacing = probe_config.cascades[cascade_idx].spacing;

    // Where rays aim at bright places there are more of them, and each counts for less.
    let aimed = ray_requests[base_ray + 1u].flags;
    let all_round = rays - AIMED_RAYS * aimed;
    var passes = false;
    if tid < rays {
        let req = ray_requests[base_ray + tid];
        let even = f32(all_round) / (4.0 * PI);
        var density = even;
        for (var i = 0u; i < aimed; i = i + 1u) {
            if dot(req.direction, ray_requests[base_ray + all_round + i * AIMED_RAYS].direction) >= AIMED_COS {
                density += f32(AIMED_RAYS) / (2.0 * PI * (1.0 - AIMED_COS));
            }
        }
        shared_weight[tid] = even / density;
        let res = ray_results[base_ray + tid];
        shared_dir[tid] = req.direction;
        shared_rad[tid] = res.radiance;
        shared_dist[tid] = res.distance;
        shared_met[tid] = res.hit_kind;
        let kind = res.hit_kind & 0xffu;
        shared_kind[tid] = kind;
        let motion = res.hit_kind >> RAY_MET_MOTION_SHIFT;
        if motion != 0u {
            passes = f32(motion & 0xffu) > 100.0 * PASSING * spacing / f32(probe_config.schedule.y);
            atomicOr(&shared_stirs, motion & RAY_STIRS);
            atomicAdd(&shared_passing, u32(passes));
            atomicAdd(&shared_within, u32(passes && kind == 2u));
        }
    }
    workgroupBarrier();
    let stirs = atomicLoad(&shared_stirs);
    let passing = atomicLoad(&shared_passing);
    let within = atomicLoad(&shared_within);
    let beside = 8u * passing > rays && 2u * passing < rays;
    if passes && 2u * passing < rays {
        shared_kind[tid] = PASSES;
    }
    if tid == 0u {
        let asked = req0.reach > 0.0;
        let covered = asked && 4u * within > rays;
        shared_skip = u32(!asked || covered);
        let state = probe_states[probe_idx].state;
        if covered && !hurried && (state & 0xffu) == PROBE_STATE_ACTIVE {
            let offset = probe_states[probe_idx].offset;
            probe_states[probe_idx].state = (state & 0xffff00u) | PROBE_STATE_INACTIVE | PROBE_COVERED;
            probe_places[probe_idx] = probe_place(PROBE_STATE_INACTIVE, offset, spacing);
        }
    }
    if workgroupUniformLoad(&shared_skip) != 0u {
        if hurried {
            if tid == 0u { staged_dist[slot * DISTANCE_TEXELS] = -1.0; }
        } else {
            keep(slot, tid, probe_idx);
        }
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
        var closest_exit = 1e9;
        var closest_front_dist = 1e9;
        var closest_front_dir = vec3<f32>(0.0);
        var light = vec3<f32>(0.0);
        var lit_rays = 0.0;
        var lamps = 0.0;
        var bounced = 0.0;
        var nearest = 1e9;
        var brightest_ray = 0u;
        // The middle of the grid, which is where the camera is.
        let c = probe_config.cascades[cascade_idx];
        let outwards = req0.origin - (vec3<f32>(c.origin_cell) + 0.5 * vec3<f32>(PROBE_GRID)) * spacing;

        var brightest = 0.0;
        for (var r = 0u; r < rays; r = r + 1u) {
            let kind = shared_kind[r];
            let d = shared_dist[r];
            let dir = shared_dir[r];
            if kind == PASSES {
                continue;
            }
            if kind != 0u {
                let at = abs(st.offset + dir * d);
                nearest = min(nearest, max(at.x, max(at.y, at.z)));
            }
            if kind == 2u {
                backfaces += u32(r < all_round);
                // Of two ways out as short, a wall's middle has them, the one towards the camera. Probes
                // in one wall then all come out on the same side.
                let exit = d + select(0.0, SAME_PLACE * spacing, dot(dir, outwards) > 0.0);
                if exit < closest_exit {
                    closest_exit = exit;
                    closest_back_dist = d;
                    closest_back_dir = dir;
                }
            } else {
                sheets += u32(kind == 3u && r < all_round);
                escapes += u32(kind == 0u && r < all_round);
                let weight = shared_weight[r];
                light += shared_rad[r] * weight;
                lit_rays += weight;
                lamps += ray_results[base_ray + r].lamps * weight;
                bounced += ray_results[base_ray + r].bounced * weight;
                // Not always the same one of several as bright, so that the rays aimed there get about.
                let bright = dot(shared_rad[r], vec3<f32>(0.2126, 0.7152, 0.0722))
                    * (1.0 + fract(f32(r + probe_config.schedule.x) * 0.618034));
                if bright > brightest {
                    brightest = bright;
                    brightest_ray = r;
                }
                if d < closest_front_dist {
                    closest_front_dist = d;
                    closest_front_dir = dir;
                }
            }
        }

        let min_front = CLEAR * spacing;
        let max_offset = 0.45 * spacing;
        // Behind a sheet is outside only where the rays also leave the scene, as they do under the
        // ground. A ceiling of one plane closes the room that is behind it.
        let quarter = all_round / 4u;
        let inside = backfaces > quarter || (backfaces + sheets > quarter && escapes > quarter);
        var next_offset = st.offset;

        // A probe moves in its own turn alone, when what it sees is found again too.
        if !hurried && inside && closest_back_dist < 1e8 {
            // Move out through the nearest backface into open space.
            let candidate = st.offset + closest_back_dir * (closest_back_dist + min_front);
            if all(abs(candidate) <= vec3<f32>(max_offset)) {
                next_offset = candidate;
            }
        } else if !hurried && !inside && closest_front_dist < min_front {
            // Straight away from the nearest surface, or to the middle of a gap too tight to clear. The
            // way a ray happens to point would leave each probe beside a wall in a place of its own.
            var opposite = 1e9;
            for (var r = 0u; r < rays; r = r + 1u) {
                if dot(shared_dir[r], closest_front_dir) < -0.8 {
                    opposite = min(opposite, shared_dist[r]);
                }
            }
            let push = min(min(min_front, 0.5 * (closest_front_dist + opposite)) - closest_front_dist, 0.25 * spacing);
            let candidate = st.offset - closest_front_dir * push;
            if push > 0.0 && all(abs(candidate) <= vec3<f32>(max_offset)) {
                next_offset = candidate;
            }
        }

        next_offset = clamp(next_offset, vec3<f32>(-max_offset), vec3<f32>(max_offset));
        next_offset = probe_offset(probe_place(0u, next_offset, spacing), spacing);
        let moved = any(next_offset != st.offset);
        let far = distance(next_offset, st.offset) > SAME_PLACE * spacing;
        st.offset = next_offset;

        // A probe that stood in a solid until now holds the light of another time.
        let came_out = prev_kind == PROBE_STATE_INACTIVE && (st.state & PROBE_COVERED) == 0u && !inside;
        // A new mean averages its first samples with equal weights, instead of keeping most of its
        // first noisy one. A fill step that only passes light on starts again each time. Rays from
        // inside geometry see black that lights nothing, so they never enter the mean.
        let age = select(prev_age, 0u, came_out || cascade_idx >= probe_config.anew_from);
        // Once that mean is full a sample counts for the pictures that it had to wait for.
        let waited = clamp(f32(probe_config.schedule.x - st.last), 1.0, f32(probe_config.schedule.y));
        st.last = probe_config.schedule.x;
        var keeps = min(f32(age) / f32(age + 1u), probe_config.hysteresis);
        if age == FULL_AGE {
            keeps = 1.0 - (1.0 - keeps) * waited / f32(probe_config.schedule.y);
        }

        // All daylight goes with the sky's, and at dusk that halves in the time a mean takes to turn
        // over. So what the probe holds goes with the sky too, but for the part that lamps give, and no
        // probe has to find out by itself that evening falls.
        let sky = ray_results[base_ray].sky;
        let all = dot(light, vec3<f32>(0.2126, 0.7152, 0.0722));
        let unseen_yet = select(st.lamplit, lamps / max(all - bounced, 1e-9), prev_age == 0u);
        let lamplit = clamp((lamps + bounced * unseen_yet) / max(all, 1e-9), 0.0, 1.0);
        st.lamplit = mix(lamplit, unseen_yet, min(f32(prev_age) / f32(prev_age + 1u), 0.9));
        let turned = clamp((sky + 1e-6) / (st.sky + 1e-6), 0.25, 4.0);
        let gain = select(mix(turned, 1.0, st.lamplit), 1.0, prev_age == 0u);
        st.sky = sky;
        st.seen.x *= pow(gain, 0.2);
        st.seen.y *= pow(gain, 0.4);
        shared_gain = sqrt(gain);

        share_with(probe_idx, req0.origin, prev_age > 0u, rays);

        // Follow a change: a door opened, a lamp lit, a crowd gone by. The light is averaged before it
        // is encoded, so the two rays that see out through a door count for what they bring.
        let sample = encoded_light(light / max(lit_rays, 1.0));
        if brightest > BRIGHT * all / max(lit_rays, 1.0) {
            let way = shared_dir[brightest_ray] * min(shared_dist[brightest_ray], BRIGHT_REACH);
            st.bright = vec4<f32>(req0.origin + way, brightest);
        } else if aimed > 0u {
            st.bright = vec4<f32>(0.0);
        }
        if stirs != 0u {
            st.hurry = st.last + STIRRED * probe_config.schedule.y;
        }
        let holds = beside && age > 0u;
        var averaged = select(age + 1u, age, holds);
        var evens = SHARED;
        if age == 0u {
            st.seen = vec4<f32>(sample, 0.01 * sample * sample, 0.0, 0.0);
        } else if !inside && !holds {
            let mean = st.seen.x;
            let away = sample - mean;
            let variance = mix(away * away, st.seen.y, min(f32(age) / f32(age + 1u), 0.95));
            let noise = sqrt(variance) + NOISE_FLOOR * max(mean, sample) + 1e-5;
            let side = select(sign(st.seen.z), sign(away), st.seen.z == 0.0);
            let evidence = max(abs(st.seen.z) + side * away / noise - SLACK, 0.0);
            let nearby = bitcast<f32>(ray_requests[base_ray + 2u].flags);
            var following = st.seen.w;
            if evidence > OWN_EVIDENCE && evidence + side * nearby > CHANGED {
                following = select(max(following, 0.5 * FOLLOWING), FOLLOWING, following == 0.0);
            }
            // A change spreads through a room, a little less at each step. Where some probes follow it and
            // others keep their means, patches of the light that was stay behind.
            // It goes no further than they see each other, or a room would send it through its walls.
            for (var i = 0u; i < 6u; i = i + 1u) {
                if shared_beside[i].share > 0.0 {
                    following = max(following, bitcast<f32>(ray_requests[base_ray + 3u + i].flags) - PROBE_CHANGE_SPREADS);
                }
            }
            if following > 0.0 {
                let since = FOLLOWING - following;
                let grown = min(since / FOLLOWING_GROWS, 1.0);
                let each = mix(FOLLOWING_SHARE.x, FOLLOWING_SHARE.y, grown);
                keeps = max(pow(1.0 - each, waited), 1.0 - FOLLOWING_MOST);
                evens = FOLLOWING_EVENS / (1.0 - keeps);
                following = max(following - waited, 0.0);
                averaged = select(min(age, FOLLOWING_AGE), min(age + 1u, HURRIED_AGE), waited < 0.5 * f32(probe_config.schedule.y));
            }
            st.seen = vec4<f32>(mix(sample, mean, keeps), variance, side * evidence, following);
        }
        shared_hysteresis = select(keeps, 1.0, inside || holds);
        shared_evens = min(evens, keeps / max(1.0 - keeps, 1e-3));
        let same_place = prev_age > 0u && !came_out;
        shared_sight_kept = max(select(keeps, 1.0, inside), select(0.0, SIGHT_KEPT, same_place && age == 0u));
        if st.seen.w > 0.0 && !inside {
            shared_sight_kept = SIGHT_FOLLOWING;
        }
        shared_new_sight = age < NEW_SIGHT && st.seen.w == 0.0;
        shared_young = age < FIRST_SAMPLES && st.seen.w == 0.0;

        // The mean describes one place, so a probe that moves starts another. One that followed a
        // change goes on from the few samples its mean then holds.
        let restart = far && prev_moves < RESTARTING_MOVES;
        let next_age = select(select(min(averaged, FULL_AGE), prev_age, inside), 0u, restart);
        let next_moves = min(prev_moves + u32(moved), RESTARTING_MOVES);
        let next_kind = select(select(PROBE_STATE_ACTIVE, PROBE_STATE_INACTIVE, inside), prev_kind, hurried);
        let rests = select(averaged >= OPEN_AIR_AGE && st.seen.w == 0.0, prev_kind == PROBE_STATE_INACTIVE, inside);
        let open_air = select(0u, PROBE_OPEN_AIR, !hurried && rests && nearest > READ_FROM * spacing);
        st.state = next_kind | (next_age << 8u) | (next_moves << 16u) | open_air;
        probe_states[probe_idx] = st;
        probe_places[probe_idx] = probe_place(next_kind, next_offset, spacing);
        if hurried { staged_dist[slot * DISTANCE_TEXELS] = f32(probe_idx); }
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
        var nearness = 0.0;
        for (var r = 0u; r < rays; r = r + 1u) {
            if shared_kind[r] == PASSES {
                continue;
            }
            let w = max(dot(texel_dir, shared_dir[r]), 0.0) * shared_weight[r];
            nearness += w / clamp(shared_dist[r], TIGHTEST * spacing, WIDEST * spacing);
            if shared_kind[r] == 2u {
                continue;
            }
            sum_rad += shared_rad[r] * w;
            sum_w += w;
        }
        let new_irr = select(vec3<f32>(0.0), PI * sum_rad / sum_w, sum_w > 1e-4);
        let held = held_light(probe_idx, texel) * vec4<f32>(vec3<f32>(shared_gain), 1.0);
        // The square root is near enough to linear that a mean of noisy samples is not much too dark, and
        // still lets a dark room's own probes outweigh a bright one behind its wall.
        var sample = sqrt(max(new_irr, vec3<f32>(0.0)));
        var beside_light = vec3<f32>(0.0);
        var beside_share = 0.0;
        for (var i = 0u; i < 6u; i = i + 1u) {
            let other = shared_beside[i];
            if other.share > 0.0 {
                beside_light += held_light(other.probe, texel).rgb * other.share;
                beside_share += other.share;
            }
        }
        beside_light *= shared_gain;
        if shared_young {
            sample = mix(sample, beside_light / max(beside_share, 1e-6), SHARED_FIRST * beside_share);
        } else {
            sample = max(sample + shared_evens * (beside_light - held.rgb * beside_share), vec3<f32>(0.0));
        }
        let open_space = select(held.a, sum_w / nearness, sum_w > 1e-4);
        staged_irr[slot * LIGHT_TEXELS + tid] = mix(vec4<f32>(sample, open_space), held, base_hysteresis);
    }

    // Threads 0..63 looping over 10x10 = 100 interior distance texels, which a hurried probe leaves alone.
    if hurried {
        return;
    }
    for (var t = tid; t < DISTANCE_TEXELS; t = t + 64u) {
        let texel = vec2<u32>(t % PROBE_DISTANCE_SIDE, t / PROBE_DISTANCE_SIDE);
        let oct = ((vec2<f32>(texel) + vec2<f32>(0.5)) / f32(PROBE_DISTANCE_SIDE)) * 2.0 - vec2<f32>(1.0);
        let distance = rays_see(oct_decode(oct), rays, FURTHEST * spacing);
        let held = max(held_distance(probe_idx, texel), 1e-3);
        var seen = mix(distance, held, shared_sight_kept);
        if shared_new_sight {
            let nearness = mix(1.0 / (distance * distance * distance), 1.0 / (held * held * held), shared_sight_kept);
            seen = pow(nearness, -1.0 / 3.0);
        }
        staged_dist[slot * DISTANCE_TEXELS + t] = seen;
    }
}
