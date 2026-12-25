// Forget the probes whose cells have just come into the volume, and ask for the rays of those whose
// turn it is. What traces them, the device's hardware or a shader, is the batch's own affair.

const PROBE_STATE_NEW: u32 = 0u;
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

fn rem_euclid_i32(a: i32, b: i32) -> i32 {
    let r = a % b;
    return select(r + b, r, r >= 0);
}

fn fibonacci_direction(ray_index: u32, ray_count: u32) -> vec3<f32> {
    let i = f32(ray_index) + 0.5;
    let n = f32(max(ray_count, 1u));
    let phi = TAU * fract(i / GOLDEN_RATIO);
    let cos_theta = 1.0 - 2.0 * i / n;
    let sin_theta = sqrt(max(1.0 - cos_theta * cos_theta, 0.0));
    return normalize(vec3<f32>(cos(phi) * sin_theta, cos_theta, sin(phi) * sin_theta));
}

@compute @workgroup_size(64, 1, 1)
fn main(@builtin(global_invocation_id) gid: vec3<u32>) {
    let dims = PROBE_GRID;
    let idx = gid.x;
    if idx >= PROBE_COUNT {
        return;
    }

    let cascade_idx = idx / PROBES_IN_CASCADE;
    let local_idx = idx - cascade_idx * PROBES_IN_CASCADE;
    let sx = local_idx % dims.x;
    let yz = local_idx / dims.x;
    let sz = yz % dims.z;
    let sy = yz / dims.z;

    let c = probe_config.cascades[cascade_idx];
    let wc = vec3<i32>(
        c.origin_cell.x + rem_euclid_i32(i32(sx) - c.origin_cell.x, i32(dims.x)),
        c.origin_cell.y + rem_euclid_i32(i32(sy) - c.origin_cell.y, i32(dims.y)),
        c.origin_cell.z + rem_euclid_i32(i32(sz) - c.origin_cell.z, i32(dims.z)),
    );

    let prev_rel = wc - c.prev_origin_cell;
    let entered = probe_config.schedule.w != 0u
        || c.reset != 0u
        || prev_rel.x < 0 || prev_rel.y < 0 || prev_rel.z < 0
        || prev_rel.x >= i32(dims.x) || prev_rel.y >= i32(dims.y) || prev_rel.z >= i32(dims.z);

    var st = probe_states[idx];
    if entered {
        st = ProbeState(vec3<f32>(0.0), PROBE_STATE_NEW, vec4<f32>(0.0), 0.0, 0.0, vec2<f32>(0.0));
        probe_states[idx] = st;
        probe_places[idx] = PROBE_STATE_NEW;
    }

    let stride = probe_config.schedule.y;
    if (idx + probe_config.schedule.x) % stride != 0u {
        return;
    }

    let slot = idx / stride;
    let origin = (vec3<f32>(wc) + vec3<f32>(0.5)) * c.spacing + st.offset;
    // A fill leaves the probes that already hold their light alone.
    let settled = probe_config.filling != 0u
        && (st.state & 0xffu) != PROBE_STATE_NEW
        && ((st.state >> 8u) & 0xffu) >= SETTLED_AGE;
    let turn = (idx + probe_config.schedule.x) / stride;
    let waits = probe_config.filling == 0u
        && (st.state & PROBE_OPEN_AIR) != 0u
        && turn % OPEN_AIR_TURNS != 0u;
    let reach = select(PROBE_REACH, 0.0, settled || waits);
    let rot = mat3x3<f32>(
        probe_config.ray_rot_x.xyz,
        probe_config.ray_rot_y.xyz,
        probe_config.ray_rot_z.xyz,
    );

    // Which probe asks, and what it was before this step: its kind and how many samples its mean has.
    let before = idx | ((st.state & 0xffffu) << 16u);
    let rays = probe_config.rays;
    for (var r = 0u; r < rays; r = r + 1u) {
        let dir = normalize(rot * fibonacci_direction(r, rays));
        ray_requests[slot * rays + r] = RayBatchRequest(origin, reach, dir, before);
    }
}
