// LIGHTING WP2: Probe volume atlas write + octahedral 1-texel wrap border pass.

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

const IRR_INTERIOR: u32 = 6u;
const IRR_TILE: u32 = 8u;
const DIST_INTERIOR: u32 = 10u;
const DIST_TILE: u32 = 12u;

@group(0) @binding(0) var<uniform> probe_config: ProbeVolumeConfig;
@group(0) @binding(1) var<storage, read> staged_irr: array<vec4<f32>>;
@group(0) @binding(2) var<storage, read> staged_dist: array<vec2<f32>>;
@group(0) @binding(3) var probe_irradiance_out: texture_storage_2d_array<rgba16float, write>;
@group(0) @binding(4) var probe_distance_out: texture_storage_2d_array<rgba16float, write>;

// Map a tile coordinate (tx, ty) in [0, tile) to the matching interior coordinate in [0, interior)
// using octahedral wrap rules for the 1-texel border.
fn oct_border_source(tx: u32, ty: u32, interior: u32) -> vec2<u32> {
    let last = interior + 1u;
    let left = tx == 0u;
    let right = tx == last;
    let top = ty == 0u;
    let bottom = ty == last;
    if (left || right) && (top || bottom) {
        // Corner wraps to the diagonally opposite interior corner.
        return vec2<u32>(
            select(0u, interior - 1u, left),
            select(0u, interior - 1u, top),
        );
    }
    if left {
        return vec2<u32>(0u, interior - 1u - (ty - 1u));
    }
    if right {
        return vec2<u32>(interior - 1u, interior - 1u - (ty - 1u));
    }
    if top {
        return vec2<u32>(interior - 1u - (tx - 1u), 0u);
    }
    if bottom {
        return vec2<u32>(interior - 1u - (tx - 1u), interior - 1u);
    }
    return vec2<u32>(tx - 1u, ty - 1u);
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

    let irr_base = slot * (IRR_INTERIOR * IRR_INTERIOR);
    let dist_base = slot * (DIST_INTERIOR * DIST_INTERIOR);
    let stride = max(probe_config.schedule.y, 1u);
    let frame_mod = probe_config.dims_frame.w % stride;
    let phase = (stride - frame_mod) % stride;
    let probe_idx = slot * stride + phase;

    let dims = probe_config.dims_frame.xyz;
    let probes_per_cascade = dims.x * dims.y * dims.z;
    let cascade_idx = probe_idx / probes_per_cascade;
    let local_idx = probe_idx - cascade_idx * probes_per_cascade;
    let sx = local_idx % dims.x;
    let yz = local_idx / dims.x;
    let sz = yz % dims.z;
    let sy = yz / dims.z;
    let tile_row = sy * dims.z + sz;

    // 8x8 = 64 irradiance texels (interior + 1px octahedral wrap border).
    let ix = tid % IRR_TILE;
    let iy = tid / IRR_TILE;
    let isrc = oct_border_source(ix, iy, IRR_INTERIOR);
    let irr_val = staged_irr[irr_base + isrc.y * IRR_INTERIOR + isrc.x].rgb;
    let irr_coord = vec2<i32>(i32(sx * IRR_TILE + ix), i32(tile_row * IRR_TILE + iy));
    textureStore(probe_irradiance_out, irr_coord, i32(cascade_idx), vec4<f32>(irr_val, 1.0));

    // 12x12 = 144 distance texels (interior + 1px octahedral wrap border).
    for (var t = tid; t < DIST_TILE * DIST_TILE; t = t + 64u) {
        let dx = t % DIST_TILE;
        let dy = t / DIST_TILE;
        let dsrc = oct_border_source(dx, dy, DIST_INTERIOR);
        let dist_val = staged_dist[dist_base + dsrc.y * DIST_INTERIOR + dsrc.x];
        let dist_coord = vec2<i32>(i32(sx * DIST_TILE + dx), i32(tile_row * DIST_TILE + dy));
        textureStore(probe_distance_out, dist_coord, i32(cascade_idx), vec4<f32>(dist_val, 0.0, 0.0));
    }
}
