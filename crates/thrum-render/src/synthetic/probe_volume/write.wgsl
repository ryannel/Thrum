// Write each updated probe's tiles into the atlas, with a border that wraps as the octahedral map does.

@group(0) @binding(0) var<uniform> probe_config: ProbeVolumeConfig;
@group(0) @binding(1) var<storage, read> staged_irr: array<vec4<f32>>;
@group(0) @binding(2) var<storage, read> staged_dist: array<f32>;
@group(0) @binding(3) var probe_atlas_out: texture_storage_2d_array<rgba16float, write>;

// Which texel inside a tile a texel of it shows. A border texel shows the one that its place wraps to.
fn oct_border_source(texel: vec2<u32>, side: u32) -> vec2<u32> {
    let last = side + 1u;
    let left = texel.x == 0u;
    let right = texel.x == last;
    let top = texel.y == 0u;
    let bottom = texel.y == last;
    if (left || right) && (top || bottom) {
        // A corner wraps to the corner across from it.
        return vec2<u32>(select(0u, side - 1u, left), select(0u, side - 1u, top));
    }
    if left || right {
        return vec2<u32>(select(0u, side - 1u, right), side - texel.y);
    }
    if top || bottom {
        return vec2<u32>(side - texel.x, select(0u, side - 1u, bottom));
    }
    return texel - vec2<u32>(1u);
}

@compute @workgroup_size(64, 1, 1)
fn main(
    @builtin(workgroup_id) wgid: vec3<u32>,
    @builtin(local_invocation_index) tid: u32,
) {
    let slot = wgid.x;
    let stride = probe_config.schedule.y;
    if slot >= probe_config.schedule.z + probes_hurried(probe_config) {
        return;
    }
    let hurried = slot >= probe_config.schedule.z;
    var probe_idx = slot * stride + (stride - probe_config.schedule.x % stride) % stride;
    if hurried {
        // Its light alone is new. What it sees waits for its own turn, with those that share the tile.
        let served = staged_dist[slot * (PROBE_DISTANCE_SIDE * PROBE_DISTANCE_SIDE)];
        if served < 0.0 {
            return;
        }
        probe_idx = u32(served);
    }
    let cascade_idx = i32(probe_idx / PROBES_IN_CASCADE);
    let probe = probe_idx % PROBES_IN_CASCADE;

    // 8x8 = 64 texels of light.
    let light = vec2<u32>(tid % PROBE_LIGHT_TILE, tid / PROBE_LIGHT_TILE);
    let light_from = oct_border_source(light, PROBE_LIGHT_SIDE);
    let light_at = slot * (PROBE_LIGHT_SIDE * PROBE_LIGHT_SIDE) + light_from.y * PROBE_LIGHT_SIDE + light_from.x;
    textureStore(probe_atlas_out, probe_light_tile(probe) + light, cascade_idx, staged_irr[light_at]);

    // 12x12 = 144 texels of distance, by the first of the four probes that share them.
    if hurried || probe_distance_channel(probe) != 0u {
        return;
    }
    for (var t = tid; t < PROBE_DISTANCE_TILE * PROBE_DISTANCE_TILE; t = t + 64u) {
        let texel = vec2<u32>(t % PROBE_DISTANCE_TILE, t / PROBE_DISTANCE_TILE);
        let seen_from = oct_border_source(texel, PROBE_DISTANCE_SIDE);
        var seen = vec4<f32>(0.0);
        for (var channel = 0u; channel < 4u; channel = channel + 1u) {
            if probe + 32u * channel < PROBES_IN_CASCADE {
                let from_slot = slot + 32u / stride * channel;
                seen[channel] = staged_dist[from_slot * (PROBE_DISTANCE_SIDE * PROBE_DISTANCE_SIDE)
                    + seen_from.y * PROBE_DISTANCE_SIDE + seen_from.x];
            }
        }
        textureStore(probe_atlas_out, probe_distance_tile(probe) + texel, cascade_idx, seen);
    }
}
