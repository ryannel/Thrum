// LIGHTING WP2: Probe volume scroll invalidation and ray-batch request generation.
//
// Never names hardware ray queries: emits generic RayBatchRequest records for
// the active ray provider to trace.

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

const PROBE_STATE_NEW: u32 = 0u;
const GOLDEN_RATIO: f32 = 1.618034;
const TAU: f32 = 6.28318530718;

@group(0) @binding(0) var<uniform> probe_config: ProbeVolumeConfig;
@group(0) @binding(1) var<storage, read_write> probe_states: array<ProbeState>;
@group(0) @binding(2) var<storage, read_write> ray_requests: array<RayBatchRequest>;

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
    let dims = probe_config.dims_frame.xyz;
    let probes_per_cascade = dims.x * dims.y * dims.z;
    let total_probes = probes_per_cascade * 4u;
    let idx = gid.x;
    if idx >= total_probes {
        return;
    }

    let cascade_idx = idx / probes_per_cascade;
    let local_idx = idx - cascade_idx * probes_per_cascade;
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
        st = ProbeState(vec3<f32>(0.0), PROBE_STATE_NEW);
        probe_states[idx] = st;
    }

    let frame_index = probe_config.dims_frame.w;
    let stride = max(probe_config.schedule.y, 1u);
    if (idx + frame_index) % stride != 0u {
        return;
    }

    let slot = idx / stride;
    let rays_per_probe = probe_config.schedule.x;
    let origin = (vec3<f32>(wc) + vec3<f32>(0.5)) * c.spacing + st.offset;
    let reach = probe_config.params.z;
    let rot = mat3x3<f32>(
        probe_config.ray_rot_x.xyz,
        probe_config.ray_rot_y.xyz,
        probe_config.ray_rot_z.xyz,
    );

    let base_ray = slot * rays_per_probe;
    for (var r = 0u; r < rays_per_probe; r = r + 1u) {
        let dir = normalize(rot * fibonacci_direction(r, rays_per_probe));
        ray_requests[base_ray + r] = RayBatchRequest(origin, reach, dir, idx);
    }
}
