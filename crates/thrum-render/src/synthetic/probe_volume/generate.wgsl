// Forget the probes whose cells have just come into the volume, and ask for the rays of those whose
// turn it is and of those that follow a change. What traces them, the device's hardware or a shader, is
// the batch's own affair.

// More samples than a fill gives any probe.
const SETTLED_AGE: u32 = 8u;
// A probe that no surface reads takes one of so many turns. That is still soon enough for whatever
// comes near it, and most probes out of doors are such.
const OPEN_AIR_TURNS: u32 = 4u;
const GOLDEN_RATIO: f32 = 1.618034;
const TAU: f32 = 6.28318530718;

@group(0) @binding(0) var<uniform> probe_config: ProbeVolumeConfig;
@group(0) @binding(1) var<storage, read_write> probe_states: array<ProbeState>;
@group(0) @binding(2) var<storage, read_write> probe_places: array<u32>;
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
    let before = probe_cell(idx) - c.prev_origin_cell;
    if probe_config.schedule.w != 0u || c.reset != 0u
        || any(before < vec3<i32>(0)) || any(before >= vec3<i32>(PROBE_GRID)) {
        probe_states[idx] = ProbeState(vec3<f32>(0.0), PROBE_STATE_NEW, vec4<f32>(0.0), 0.0, 0.0, 0u, 0u);
        probe_places[idx] = PROBE_STATE_NEW;
    }
}

// The evidence that the four probes beside one at its own height have of a change, a rise above nothing
// and a fall below, and the most pictures for which one of them still follows a change.
fn beside_a_change(probe_idx: u32) -> vec2<f32> {
    var found = vec2<f32>(0.0);
    for (var i = 0u; i < 4u; i = i + 1u) {
        let other = probe_beside(probe_idx, i);
        if other >= 0 && (probe_states[other].state & 0xffu) == PROBE_STATE_ACTIVE {
            let seen = probe_states[other].seen;
            found = vec2<f32>(found.x + seen.z, max(found.y, seen.w));
        }
    }
    return found;
}

// The probe that one of the further places of a step serves, or PROBE_COUNT. Of those that are its own to
// look after and follow a change or see something move, it takes one of the finest grid, and there the one
// that has waited longest. The probes in any box of 8 by 6 cells, two high, have places of their own, so a
// room is served in every picture or every other. No place depends on what another finds, so that a run
// repeats exactly.
fn hurried_probe(place: u32) -> u32 {
    let frame = probe_config.schedule.x;
    var chosen = PROBE_COUNT;
    var longest = 0u;
    for (var cascade_idx = 0u; cascade_idx < PROBE_COUNT / PROBES_IN_CASCADE && chosen == PROBE_COUNT; cascade_idx = cascade_idx + 1u) {
        let origin = probe_config.cascades[cascade_idx].origin_cell;
        for (var row = 0u; row < PROBE_GRID.y * PROBE_GRID.z; row = row + 1u) {
            var cell = origin + vec3<i32>(0, i32(row / PROBE_GRID.z), i32(row % PROBE_GRID.z));
            let along = (place - bitcast<u32>(cell.x + 8 * cell.z + 48 * cell.y)) % PROBES_HURRIED;
            if along >= PROBE_GRID.x {
                continue;
            }
            cell.x += i32(along);
            let idx = probe_at(cascade_idx, cell);
            let state = probe_states[idx].state;
            let waited = frame - probe_states[idx].last;
            let has_light = (state & 0xffu) == PROBE_STATE_ACTIVE && ((state >> 8u) & 0xffu) != 0u;
            if waited <= longest || !has_light || probe_in_turn(idx) {
                continue;
            }
            let stirred = bitcast<i32>(probe_states[idx].hurry - frame) > 0;
            if stirred || probe_states[idx].seen.w > 0.0 || beside_a_change(idx).y > PROBE_CHANGE_SPREADS {
                chosen = idx;
                longest = waited;
            }
        }
    }
    return chosen;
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
    let hurried = slot >= regular;
    var idx = slot * stride + (stride - probe_config.schedule.x % stride) % stride;
    if hurried {
        // At half the pace a picture serves every other place, and the next picture the rest.
        let pace = stride / PROBE_TURN;
        idx = hurried_probe((slot - regular) * pace + probe_config.schedule.x % pace);
    }
    let rays = probe_config.rays;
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
    // mean has. The next two say what those beside it know of a change. The blend writes that for some
    // probes while it works out others, so none may ask it then.
    let nearby = beside_a_change(idx);
    let says = array<u32, 3>(idx | ((st.state & 0xffffu) << 16u), bitcast<u32>(nearby.x), bitcast<u32>(nearby.y));
    for (var r = 0u; r < rays; r = r + 1u) {
        let even = fibonacci_direction(r, rays);
        let dir = normalize(select(rot * even, turned(even, probe_config.hurried_turn), hurried));
        ray_requests[slot * rays + r] = RayBatchRequest(origin, reach, dir, says[min(r, 2u)]);
    }
}
