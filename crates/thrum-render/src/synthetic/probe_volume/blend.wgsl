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
const FOLLOWING_FIRST: f32 = 0.8;
const FOLLOWING_STEP: f32 = 0.03;
const FOLLOWING_LAST: f32 = 0.5;
const FOLLOWING_AGE: u32 = 3u;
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
// For so many samples what a probe sees is the same kind of mean over time as over its rays, where what
// is near counts for most. Later a plain mean lets it see again soon where a door stood.
const NEW_SIGHT: u32 = 8u;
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
var<workgroup> shared_hysteresis: f32;
var<workgroup> shared_sight_kept: f32;
var<workgroup> shared_new_sight: bool;
var<workgroup> shared_skip: u32;
var<workgroup> shared_young: bool;
var<workgroup> shared_gain: f32;
var<workgroup> shared_beside: array<Beside, 6>;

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

// One of the six probes beside one, and how much of the light they share it gives.
struct Beside {
    probe: u32,
    share: f32,
}

// The six probes beside one: the four at its own height, then those above and below.
fn beside(cascade_idx: u32, storage: vec3<u32>, at: u32) -> i32 {
    let dims = vec3<i32>(PROBE_GRID);
    let origin = probe_config.cascades[cascade_idx].origin_cell;
    let one = 1 - 2 * i32(at & 1u);
    let step = select(select(vec3<i32>(0, one, 0), vec3<i32>(0, 0, one), at < 4u), vec3<i32>(one, 0, 0), at < 2u);
    let place = vec3<i32>(storage);
    let cell = vec3<i32>(
        rem_euclid_i32(place.x - origin.x, dims.x),
        rem_euclid_i32(place.y - origin.y, dims.y),
        rem_euclid_i32(place.z - origin.z, dims.z),
    ) + step;
    if any(cell < vec3<i32>(0)) || any(cell >= dims) {
        return -1;
    }
    let next = (place + step + dims) % dims;
    return ((i32(cascade_idx) * dims.y + next.y) * dims.z + next.z) * dims.x + next.x;
}

// The evidence of the four probes beside one at its own height, a rise above nothing and a fall
// below, and the most updates that one of them still follows a change for. A step updates none of the
// four with the one, so this never depends on which runs first.
fn beside_a_change(cascade_idx: u32, storage: vec3<u32>) -> vec2<f32> {
    var found = vec2<f32>(0.0);
    for (var i = 0u; i < 4u; i = i + 1u) {
        let probe = beside(cascade_idx, storage, i);
        if probe >= 0 {
            let other = probe_states[probe];
            if (other.state & 0xffu) == PROBE_STATE_ACTIVE {
                found = vec2<f32>(found.x + other.seen.z, max(found.y, other.seen.w));
            }
        }
    }
    return found;
}

// How far the step's rays see in a direction. Nearness counts by its cube, so that a place in the
// corner of two walls is as near as the nearer one, and a direction that skims the edge of a roof
// counts as blocked: the sky past the edge does not light the room below. The half as many rays of a sweep
// that only passes light on leave wider gaps, in which such an edge would be missed. So more of them count
// for a direction there, and what is near counts for more.
fn rays_see(direction: vec3<f32>, rays: u32, furthest: f32) -> f32 {
    let few = rays < PROBE_RAYS;
    var nearness = 0.0;
    var weight = 0.0;
    for (var r = 0u; r < rays; r = r + 1u) {
        let d = max(min(shared_dist[r], furthest) * select(1.0, 0.2, shared_kind[r] == 2u), 1e-3);
        // To the power of 64, or of 32.
        var w = max(dot(direction, shared_dir[r]), 0.0);
        w *= w;
        w *= w;
        w *= w;
        w *= w;
        w *= w;
        w = select(w * w, w, few);
        let cube = d * d * d;
        nearness += w / select(cube, cube * d * d, few);
        weight += w;
    }
    return select(furthest, pow(weight / nearness, select(1.0 / 3.0, 0.2, few)), weight > 1e-6);
}

// What each neighbour gives, by how well the two see each other. One above or below is updated by the
// same step, so what it was before comes from what it asked for.
fn share_with(cascade_idx: u32, storage: vec3<u32>, position: vec3<f32>, held: bool, rays: u32) {
    let c = probe_config.cascades[cascade_idx];
    let stride = probe_config.schedule.y;
    var sum = 0.0;
    for (var i = 0u; i < 6u; i = i + 1u) {
        shared_beside[i] = Beside(0u, 0.0);
        let probe = beside(cascade_idx, storage, i);
        if probe < 0 || rays < PROBE_RAYS {
            continue;
        }
        let other = u32(probe);
        var state = probe_states[other].state;
        var at = vec3<f32>(0.0);
        if (other + probe_config.schedule.x) % stride == 0u {
            let asked = ray_requests[other / stride * rays];
            state = asked.flags >> 16u;
            at = asked.origin;
        } else {
            let dims = vec3<i32>(PROBE_GRID);
            let local = i32(other % PROBES_IN_CASCADE);
            let place = vec3<i32>(local % dims.x, local / dims.x / dims.z, local / dims.x % dims.z) - c.origin_cell;
            let cell = c.origin_cell + vec3<i32>(
                rem_euclid_i32(place.x, dims.x), rem_euclid_i32(place.y, dims.y), rem_euclid_i32(place.z, dims.z));
            at = (vec3<f32>(cell) + vec3<f32>(0.5)) * c.spacing + probe_states[other].offset;
        }
        if (state & 0xffu) != PROBE_STATE_ACTIVE || ((state >> 8u) & 0xffu) == 0u {
            continue;
        }
        let across = at - position;
        let apart = length(across);
        let way = across / apart;
        var sees = 0.0;
        if held {
            sees = probe_sees(cascade_idx, local_number(cascade_idx, storage), way);
        } else {
            sees = rays_see(way, rays, FURTHEST * c.spacing);
        }
        let short = apart - min(sees, probe_sees(cascade_idx, other % PROBES_IN_CASCADE, -way));
        let weight = clamp(1.0 - max(short, 0.0) / (SHARED_SHORT * c.spacing), 0.0, 1.0);
        shared_beside[i] = Beside(other, weight);
        sum += weight;
    }
    let share = min(sum / SHARED_BY, 1.0) / max(sum, 1e-6);
    for (var i = 0u; i < 6u; i = i + 1u) {
        shared_beside[i].share *= share;
    }
}

fn local_number(cascade_idx: u32, storage: vec3<u32>) -> u32 {
    return (storage.y * PROBE_GRID.z + storage.z) * PROBE_GRID.x + storage.x;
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
    let probe_idx = req0.flags & 0xffffu;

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
        var closest_exit = 1e9;
        var closest_front_dist = 1e9;
        var closest_front_dir = vec3<f32>(0.0);
        var light = vec3<f32>(0.0);
        var lit_rays = 0.0;
        var lamps = 0.0;
        var bounced = 0.0;
        var nearest = 1e9;
        // The middle of the grid, which is where the camera is.
        let c = probe_config.cascades[cascade_idx];
        let outwards = req0.origin - (vec3<f32>(c.origin_cell) + 0.5 * vec3<f32>(dims)) * spacing;

        for (var r = 0u; r < rays; r = r + 1u) {
            let kind = shared_kind[r];
            let d = shared_dist[r];
            let dir = shared_dir[r];
            if kind != 0u {
                let at = abs(st.offset + dir * d);
                nearest = min(nearest, max(at.x, max(at.y, at.z)));
            }
            if kind == 2u {
                backfaces = backfaces + 1u;
                // Of two ways out as short, a wall's middle has them, the one towards the camera. Probes
                // in one wall then all come out on the same side.
                let exit = d + select(0.0, SAME_PLACE * spacing, dot(dir, outwards) > 0.0);
                if exit < closest_exit {
                    closest_exit = exit;
                    closest_back_dist = d;
                    closest_back_dir = dir;
                }
            } else {
                sheets += u32(kind == 3u);
                escapes += u32(kind == 0u);
                light += shared_rad[r];
                lit_rays += 1.0;
                lamps += ray_results[base_ray + r].lamps;
                bounced += ray_results[base_ray + r].bounced;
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
        let quarter = rays / 4u;
        let inside = backfaces > quarter || (backfaces + sheets > quarter && escapes > quarter);
        var next_offset = st.offset;

        if inside && closest_back_dist < 1e8 {
            // Move out through the nearest backface into open space.
            let candidate = st.offset + closest_back_dir * (closest_back_dist + min_front);
            if all(abs(candidate) <= vec3<f32>(max_offset)) {
                next_offset = candidate;
            }
        } else if !inside && closest_front_dist < min_front {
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
        let came_out = prev_kind == PROBE_STATE_INACTIVE && !inside;
        // A new mean averages its first samples with equal weights, instead of keeping most of its
        // first noisy one. A fill step that only passes light on starts again each time. Rays from
        // inside geometry see black that lights nothing, so they never enter the mean.
        let age = select(prev_age, 0u, came_out || cascade_idx >= probe_config.anew_from);
        var keeps = min(f32(age) / f32(age + 1u), probe_config.hysteresis);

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
            let nearby = beside_a_change(cascade_idx, vec3<u32>(sx, sy, sz));
            var following = st.seen.w;
            if evidence > OWN_EVIDENCE && evidence + side * nearby.x > CHANGED {
                following = select(max(following, 0.5 * FOLLOWING_UPDATES), FOLLOWING_UPDATES, following == 0.0);
            }
            // A change spreads through a room, a little less at each step. Where some probes follow it and
            // others keep their means, patches of the light that was stay behind.
            following = max(following, nearby.y - 1.0);
            if following > 0.0 {
                let since = FOLLOWING_UPDATES - following;
                keeps = 1.0 - max(FOLLOWING_FIRST - FOLLOWING_STEP * since, FOLLOWING_LAST);
                following -= 1.0;
                averaged = min(age, FOLLOWING_AGE);
            }
            st.seen = vec4<f32>(mix(sample, mean, keeps), variance, side * evidence, following);
        }
        shared_hysteresis = select(keeps, 1.0, inside);
        let same_place = prev_age > 0u && !came_out;
        shared_sight_kept = max(shared_hysteresis, select(0.0, SIGHT_KEPT, same_place && age == 0u));
        shared_new_sight = age < NEW_SIGHT && st.seen.w == 0.0;
        shared_young = age < FIRST_SAMPLES && st.seen.w == 0.0;
        share_with(cascade_idx, vec3<u32>(sx, sy, sz), req0.origin, prev_age > 0u, rays);

        // The mean describes one place, so a probe that moves starts another. One that followed a
        // change goes on from the few samples its mean then holds.
        let restart = far && prev_moves < RESTARTING_MOVES;
        let next_age = select(select(min(averaged, 32u), prev_age, inside), 0u, restart);
        let next_moves = min(prev_moves + u32(moved), RESTARTING_MOVES);
        let next_kind = select(PROBE_STATE_ACTIVE, PROBE_STATE_INACTIVE, inside);
        let rests = select(averaged >= OPEN_AIR_AGE && st.seen.w == 0.0, prev_kind == PROBE_STATE_INACTIVE, inside);
        let open_air = select(0u, PROBE_OPEN_AIR, rests && nearest > READ_FROM * spacing);
        st.state = next_kind | (next_age << 8u) | (next_moves << 16u) | open_air;
        probe_states[probe_idx] = st;
        probe_places[probe_idx] = probe_place(next_kind, next_offset, spacing);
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
            let w = max(dot(texel_dir, shared_dir[r]), 0.0);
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
            let most = base_hysteresis / max(1.0 - base_hysteresis, 1e-3);
            sample = max(sample + min(SHARED, most) * (beside_light - held.rgb * beside_share), vec3<f32>(0.0));
        }
        let open_space = select(held.a, sum_w / nearness, sum_w > 1e-4);
        staged_irr[slot * LIGHT_TEXELS + tid] = mix(vec4<f32>(sample, open_space), held, base_hysteresis);
    }

    // Threads 0..63 looping over 10x10 = 100 interior distance texels.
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
