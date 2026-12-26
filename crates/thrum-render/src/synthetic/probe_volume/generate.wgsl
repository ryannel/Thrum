// Forget the probes whose cells have just come into the volume, and ask for the rays of those whose
// turn it is and of those that follow a change. What traces them, the device's hardware or a shader, is
// the batch's own affair.

// More samples than a fill gives any probe.
const SETTLED_AGE: u32 = 8u;
// A probe that no surface reads takes one of so many turns. That is still soon enough for whatever
// comes near it, and most probes out of doors are such.
const OPEN_AIR_TURNS: u32 = 4u;
const FOLLOWERS_FIRST: u32 = 8u;
const GOLDEN_RATIO: f32 = 1.618034;
const TAU: f32 = 6.28318530718;

@group(0) @binding(0) var<uniform> probe_config: ProbeVolumeConfig;
@group(0) @binding(1) var<storage, read_write> probe_states: array<ProbeState>;
@group(0) @binding(2) var<storage, read_write> volume: ProbeVolume;
@group(0) @binding(3) var<storage, read_write> ray_requests: array<RayBatchRequest>;

fn fibonacci_direction(ray_index: u32, ray_count: u32) -> vec3<f32> {
    let i = f32(ray_index) + 0.5;
    let n = f32(max(ray_count, 1u));
    let phi = TAU * fract(i / GOLDEN_RATIO);
    let cos_theta = 1.0 - 2.0 * i / n;
    let sin_theta = sqrt(max(1.0 - cos_theta * cos_theta, 0.0));
    return normalize(vec3<f32>(cos(phi) * sin_theta, cos_theta, sin(phi) * sin_theta));
}

@compute @workgroup_size(64, 1, 1)
fn enter(@builtin(global_invocation_id) gid: vec3<u32>) {
    let idx = gid.x;
    if idx >= PROBE_COUNT {
        return;
    }
    let c = probe_config.cascades[idx / PROBES_IN_CASCADE];
    // From here on readers find the grids where this picture has them.
    if idx % PROBES_IN_CASCADE == 0u { volume.cascades[idx / PROBES_IN_CASCADE] = c; }
    let before = probe_cell(idx) - c.prev_origin_cell;
    if probe_config.schedule.w != 0u || c.reset != 0u
        || any(before < vec3<i32>(0)) || any(before >= vec3<i32>(PROBE_GRID)) {
        probe_states[idx] = ProbeState(vec3<f32>(0.0), PROBE_STATE_NEW, vec4<f32>(0.0), 0.0, 0.0, 0u, 0u, vec4<f32>(0.0));
        volume.places[idx] = PROBE_STATE_NEW;
    }
}

// What the six probes beside one know of a change: the evidence that the four at its own height have together, a
// rise above nothing and a fall below, and for how many pictures each of the six still follows one.
struct Nearby {
    evidence: f32,
    follows: array<f32, 6>,
}

fn nearby(probe_idx: u32) -> Nearby {
    var found: Nearby;
    for (var i = 0u; i < 6u; i = i + 1u) {
        let other = probe_beside(probe_idx, i);
        if other >= 0 && (probe_states[other].state & 0xffu) == PROBE_STATE_ACTIVE {
            let seen = probe_states[other].seen;
            found.evidence += select(0.0, seen.z, i < 4u);
            found.follows[i] = seen.w;
        }
    }
    return found;
}

// Whether a probe beside one follows a change that goes on to it.
fn beside_a_change(probe_idx: u32) -> bool {
    let known = nearby(probe_idx);
    var longest = 0.0;
    for (var i = 0u; i < 6u; i = i + 1u) {
        longest = max(longest, known.follows[i]);
    }
    return longest > PROBE_CHANGE_SPREADS;
}

// The probe of a row of a grid that is one of the further places' own to look after, or PROBE_COUNT where none
// in that row is. The probes in any box of 8 by 6 cells, two high, have places of their own, so a room is
// served in every picture or every other.
fn looked_after(place: u32, cascade_idx: u32, row: u32) -> u32 {
    var cell = probe_config.cascades[cascade_idx].origin_cell
        + vec3<i32>(0, i32(row / PROBE_GRID.z), i32(row % PROBE_GRID.z));
    let along = (place - bitcast<u32>(cell.x + 8 * cell.z + 48 * cell.y)) % PROBES_HURRIED;
    if along >= PROBE_GRID.x {
        return PROBE_COUNT;
    }
    cell.x += i32(along);
    return probe_at(cascade_idx, cell);
}

// The first to be served of the probes that a place looks after: how fine its grid is in the top two bits,
// then how long it has waited, then how far its row is from the last.
var<workgroup> first_served: atomic<u32>;

// Finds the probe that each of the further places of a step serves, one workgroup to a place, and leaves its
// number in the place's first request, or PROBE_COUNT. Of those that follow a change or see something move, it
// is one of the finest grid, and there the one that has waited longest. Waiting counts for more where a change
// is followed: a door that opens is seen from all over the yard as well, where it changes nothing. No place
// depends on what another finds, so that a run repeats exactly.
@compute @workgroup_size(64, 1, 1)
fn choose(
    @builtin(workgroup_id) wgid: vec3<u32>,
    @builtin(local_invocation_index) tid: u32,
) {
    let frame = probe_config.schedule.x;
    // At half the pace a picture serves every other place, and the next picture the rest.
    let pace = probe_config.schedule.y / PROBE_TURN;
    let place = wgid.x * pace + frame % pace;
    let rows = PROBE_GRID.y * PROBE_GRID.z;
    for (var at = tid; at < rows * (PROBE_COUNT / PROBES_IN_CASCADE); at = at + 64u) {
        let idx = looked_after(place, at / rows, at % rows);
        if idx == PROBE_COUNT || probe_in_turn(idx) {
            continue;
        }
        let state = probe_states[idx].state;
        let has_light = (state & 0xffu) == PROBE_STATE_ACTIVE && ((state >> 8u) & 0xffu) != 0u;
        if !has_light || (state & PROBE_OPEN_AIR) != 0u {
            continue;
        }
        let stirred = bitcast<i32>(probe_states[idx].hurry - frame) > 0;
        let follows = probe_states[idx].seen.w > 0.0;
        if follows || stirred || beside_a_change(idx) {
            let waited = min(frame - probe_states[idx].last, 0x7ffffu) * select(1u, FOLLOWERS_FIRST, follows);
            atomicMax(&first_served, ((3u - at / rows) << 30u) | (waited << 8u) | (255u - at % rows));
        }
    }
    workgroupBarrier();
    if tid == 0u {
        let first = atomicLoad(&first_served);
        var idx = PROBE_COUNT;
        if first != 0u {
            idx = looked_after(place, 3u - (first >> 30u), 255u - (first & 0xffu));
        }
        ray_requests[(probe_config.schedule.z + wgid.x) * probe_config.rays].flags = idx;
    }
}

// Two directions at right angles to one and to each other (Duff 2017).
fn across(z: vec3<f32>) -> mat3x3<f32> {
    let s = select(-1.0, 1.0, z.z >= 0.0);
    let a = -1.0 / (s + z.z);
    let b = z.x * z.y * a;
    return mat3x3<f32>(vec3<f32>(1.0 + s * z.x * z.x * a, s * b, -s * z.x), vec3<f32>(b, s + z.y * z.y * a, -z.y), z);
}

// The bright places at which a probe aims: its own, and of those that the probes beside it found the
// one that would give it the most light and is not the same.
struct Aims {
    count: u32,
    at: array<vec3<f32>, AIMED_MOST>,
}

fn aims(probe_idx: u32, origin: vec3<f32>, spacing: f32) -> Aims {
    var aims: Aims;
    let own = probe_states[probe_idx].bright;
    if own.w > 0.0 {
        aims.at[0] = normalize(own.xyz - origin);
        aims.count = 1u;
    }
    var most = 0.0;
    var towards = vec3<f32>(0.0);
    for (var i = 0u; i < 6u; i = i + 1u) {
        let other = probe_beside(probe_idx, i);
        if other < 0 {
            continue;
        }
        let bright = probe_states[other].bright;
        let way = bright.xyz - origin;
        let far = max(dot(way, way), 0.01 * spacing * spacing);
        if bright.w > most * far && (aims.count == 0u || dot(way, aims.at[0]) < AIMED_COS * sqrt(far)) {
            most = bright.w / far;
            towards = way / sqrt(far);
        }
    }
    if most > 0.0 {
        aims.at[aims.count] = towards;
        aims.count += 1u;
    }
    return aims;
}

// A turn of its own for each probe, as a quaternion (Shoemake 1992). Probes that all looked the same way would
// find a small bright place together or not at all, and their errors would not even out.
fn own_turn(probe_idx: u32) -> vec4<f32> {
    // PCG (Jarzynski and Olano 2020).
    let state = probe_idx * 747796405u + 2891336453u;
    let word = ((state >> ((state >> 28u) + 4u)) ^ state) * 277803737u;
    let hash = (word >> 22u) ^ word;
    let part = f32(hash & 0x3ffu) / 1024.0;
    let angles = TAU * vec2<f32>(f32((hash >> 10u) & 0x7ffu), f32(hash >> 21u)) / 2048.0;
    return vec4<f32>(
        sqrt(1.0 - part) * vec2<f32>(sin(angles.x), cos(angles.x)),
        sqrt(part) * vec2<f32>(sin(angles.y), cos(angles.y)),
    );
}

fn turned(direction: vec3<f32>, turn: vec4<f32>) -> vec3<f32> {
    return direction + 2.0 * cross(turn.xyz, cross(turn.xyz, direction) + turn.w * direction);
}

@compute @workgroup_size(64, 1, 1)
fn main(@builtin(global_invocation_id) gid: vec3<u32>) {
    let slot = gid.x;
    let regular = probe_config.schedule.z;
    if slot >= regular + probes_hurried(probe_config) {
        return;
    }
    let stride = probe_config.schedule.y;
    let rays = probe_config.rays;
    let hurried = slot >= regular;
    var idx = slot * stride + (stride - probe_config.schedule.x % stride) % stride;
    if hurried {
        idx = ray_requests[slot * rays].flags;
    }
    if idx >= PROBE_COUNT {
        for (var r = 0u; r < rays; r = r + 1u) {
            ray_requests[slot * rays + r].reach = 0.0;
        }
        return;
    }

    let st = probe_states[idx];
    let spacing = probe_config.cascades[idx / PROBES_IN_CASCADE].spacing;
    let origin = (vec3<f32>(probe_cell(idx)) + vec3<f32>(0.5)) * spacing + st.offset;
    // A fill leaves the probes that already hold their light alone.
    let settled = probe_config.filling != 0u
        && (st.state & 0xffu) != PROBE_STATE_NEW
        && ((st.state >> 8u) & 0xffu) >= SETTLED_AGE;
    let turn = (idx + probe_config.schedule.x) / stride;
    let waits = !hurried && probe_config.filling == 0u
        && (st.state & PROBE_OPEN_AIR) != 0u
        && turn % OPEN_AIR_TURNS != 0u;
    let reach = select(PROBE_REACH, 0.0, settled || waits);
    let rot = mat3x3<f32>(
        probe_config.ray_rot_x.xyz,
        probe_config.ray_rot_y.xyz,
        probe_config.ray_rot_z.xyz,
    );

    // The first ray says which probe asks and what it was before this step: its kind and how many samples its
    // mean has. The second says at how many bright places the last rays aim, and the next seven what those beside
    // it know of a change. The blend writes that for some probes while it works out others, so none may ask it then.
    var aims_at: Aims;
    if hurried || (st.seen.w > 0.0 && rays == PROBE_RAYS) {
        aims_at = aims(idx, origin, spacing);
    }
    let known = nearby(idx);
    var says: array<u32, 9>;
    says[0] = idx | ((st.state & 0xffffu) << 16u);
    says[1] = aims_at.count;
    says[2] = bitcast<u32>(known.evidence);
    for (var i = 0u; i < 6u; i = i + 1u) {
        says[3u + i] = bitcast<u32>(known.follows[i]);
    }
    let own = own_turn(idx);
    let all_round = rays - AIMED_RAYS * aims_at.count;
    for (var r = 0u; r < rays; r = r + 1u) {
        var dir = vec3<f32>(0.0);
        if r < all_round {
            let even = fibonacci_direction(r, all_round);
            dir = normalize(select(rot * even, turned(turned(even, own), probe_config.hurried_turn), hurried));
        } else {
            let one = (r - all_round) % AIMED_RAYS;
            let up = 1.0 - (1.0 - AIMED_COS) * f32(one) / f32(AIMED_RAYS);
            let angle = TAU * (f32(one) / GOLDEN_RATIO + probe_config.hurried_turn.x);
            let out = sqrt(max(1.0 - up * up, 0.0));
            dir = normalize(across(aims_at.at[(r - all_round) / AIMED_RAYS]) * vec3<f32>(out * cos(angle), out * sin(angle), up));
        }
        ray_requests[slot * rays + r] = RayBatchRequest(origin, reach, dir, select(0u, says[min(r, 8u)], r < 9u));
    }
}
