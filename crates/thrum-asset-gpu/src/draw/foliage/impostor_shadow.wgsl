// Sun depth-only caster for octahedral impostors.
// Uses the Sun direction in plant-local space (pre-selected in view_indices/view_weights).

struct ImpostorViewEntry {
    direction_extent_x: vec4<f32>,
    right_extent_y: vec4<f32>,
    up_depth_near: vec4<f32>,
    tile_xywh: vec4<f32>,
    depth_far_pad: vec4<f32>,
}

struct ImpostorTable {
    pivot_half_extent: vec4<f32>,
    colour_roughness: vec4<f32>,
    current_wind: vec4<f32>,
    previous_wind: vec4<f32>,
    views: array<ImpostorViewEntry, 18>,
}

@group(0) @binding(0) var<uniform> light_view_projection: mat4x4<f32>;
@group(2) @binding(0) var<uniform> impostor_table: ImpostorTable;
@group(2) @binding(1) var impostor_colour: texture_2d<f32>;

struct ImpostorInstanceInput {
    @location(0) model0: vec4<f32>,
    @location(1) model1: vec4<f32>,
    @location(2) model2: vec4<f32>,
    @location(3) model3: vec4<f32>,
    @location(4) phase_flags: vec4<f32>,
    @location(5) view_indices: vec4<u32>,
    @location(6) view_weights: vec4<f32>,
}

struct ImpostorCasterVarying {
    @builtin(position) position: vec4<f32>,
    @location(0) local_pos: vec3<f32>,
    @location(1) @interpolate(flat) local_sun: vec3<f32>,
    @location(2) @interpolate(flat) view_indices: vec4<u32>,
    @location(3) @interpolate(flat) view_weights: vec4<f32>,
}

fn impostor_coarse_sway(wind_time: vec4<f32>, phase: f32) -> vec2<f32> {
    let broad = wind_time.z * 1.15 + phase;
    return wind_time.xy * (0.036 + 0.014 * sin(broad));
}

@vertex fn impostor_shadow(
    @builtin(vertex_index) vid: u32,
    inst: ImpostorInstanceInput,
) -> ImpostorCasterVarying {
    var corners = array<vec2<f32>, 6>(
        vec2<f32>(-1.0, -1.0),
        vec2<f32>( 1.0, -1.0),
        vec2<f32>( 1.0,  1.0),
        vec2<f32>(-1.0, -1.0),
        vec2<f32>( 1.0,  1.0),
        vec2<f32>(-1.0,  1.0),
    );
    let corner = corners[vid % 6u];
    let model = mat4x4<f32>(inst.model0, inst.model1, inst.model2, inst.model3);
    let pivot_local = impostor_table.pivot_half_extent.xyz;
    let half_extent = impostor_table.pivot_half_extent.w;
    let scale = max(inst.phase_flags.w, 1e-4);
    let sway = impostor_coarse_sway(impostor_table.current_wind, inst.phase_flags.x) * 0.5;
    let world_pivot = (model * vec4<f32>(pivot_local, 1.0)).xyz + vec3<f32>(sway.x, 0.0, sway.y);

    // Extract orthonormal light basis from orthographic light_view_projection rows 0 and 1.
    let l_right = normalize(vec3<f32>(
        light_view_projection[0][0],
        light_view_projection[1][0],
        light_view_projection[2][0],
    ));
    let l_up = normalize(vec3<f32>(
        light_view_projection[0][1],
        light_view_projection[1][1],
        light_view_projection[2][1],
    ));
    let l_toward_sun = normalize(cross(l_right, l_up));

    let radius = half_extent * scale * 1.35;
    let world_corner = world_pivot + (l_right * corner.x + l_up * corner.y) * radius;

    let inv_scale2 = 1.0 / (scale * scale);
    let rot_scale = mat3x3<f32>(inst.model0.xyz, inst.model1.xyz, inst.model2.xyz);
    let inv_rot = transpose(rot_scale) * inv_scale2;

    var out: ImpostorCasterVarying;
    out.position = light_view_projection * vec4<f32>(world_corner, 1.0);
    out.local_pos = inv_rot * (world_corner - inst.model3.xyz - vec3<f32>(sway.x, 0.0, sway.y));
    out.local_sun = normalize(inv_rot * l_toward_sun);
    out.view_indices = inst.view_indices;
    out.view_weights = inst.view_weights;
    return out;
}

// Where a dissolving geometry tier of the same plant also casts into this layer, the impostor
// keeps only its own coverage interval (packed in view_indices.w); elsewhere it casts whole.
override impostor_dissolve: bool = false;

@fragment fn impostor_shadow_cutout(input: ImpostorCasterVarying) {
    if impostor_dissolve && plant_dissolved(input.position.xy, unpack2x16unorm(input.view_indices.w)) {
        discard;
    }
    let pivot_m = impostor_table.pivot_half_extent.xyz;
    let indices = array<u32, 3>(input.view_indices.x, input.view_indices.y, input.view_indices.z);
    let weights = array<f32, 3>(input.view_weights.x, input.view_weights.y, input.view_weights.z);

    var cov_sum = 0.0;
    for (var k = 0u; k < 3u; k = k + 1u) {
        let w = weights[k];
        if w <= 0.001 { continue; }
        let entry = impostor_table.views[indices[k]];
        let v_right = entry.right_extent_y.xyz;
        let ext_x = entry.direction_extent_x.w;
        let v_up = entry.up_depth_near.xyz;
        let ext_y = entry.right_extent_y.w;
        let tile = entry.tile_xywh;
        let rel = input.local_pos - pivot_m;
        let u = dot(rel, v_right) / ext_x + 0.5;
        let v = 0.5 - dot(rel, v_up) / ext_y;
        if u < 0.0 || u > 1.0 || v < 0.0 || v > 1.0 { continue; }
        let px = vec2<i32>(tile.xy) + clamp(
            vec2<i32>(floor(vec2<f32>(u, v) * tile.zw)),
            vec2<i32>(0),
            vec2<i32>(tile.zw) - vec2<i32>(1),
        );
        cov_sum += w * textureLoad(impostor_colour, px, 0).a;
    }
    if cov_sum < 0.5 { discard; }
}
