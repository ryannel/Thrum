// Octahedral relightable far-crown impostor shader.
// Samples the three neighbouring capture tiles at mip 0 strictly inside each tile's declared
// rectangle, reprojects each covered surface using its recorded basis and depth range, decodes
// its object-space normal and shades through the scene's own `shade_material`.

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

@group(2) @binding(6) var<uniform> impostor_table: ImpostorTable;
@group(2) @binding(7) var impostor_colour: texture_2d<f32>;
@group(2) @binding(8) var impostor_data: texture_2d<f32>;

struct ImpostorInstanceInput {
    @location(0) model0: vec4<f32>,
    @location(1) model1: vec4<f32>,
    @location(2) model2: vec4<f32>,
    @location(3) model3: vec4<f32>,
    @location(4) phase_flags: vec4<f32>,
    @location(5) view_indices: vec4<u32>,
    @location(6) view_weights: vec4<f32>,
}

struct ImpostorVarying {
    @builtin(position) position: vec4<f32>,
    @location(0) world_pos: vec3<f32>,
    @location(1) @interpolate(flat) model0: vec4<f32>,
    @location(2) @interpolate(flat) model1: vec4<f32>,
    @location(3) @interpolate(flat) model2: vec4<f32>,
    @location(4) @interpolate(flat) model3: vec4<f32>,
    @location(5) @interpolate(flat) phase_flags: vec4<f32>,
    @location(6) @interpolate(flat) view_indices: vec4<u32>,
    @location(7) @interpolate(flat) view_weights: vec4<f32>,
}

fn impostor_coarse_sway(wind_time: vec4<f32>, phase: f32) -> vec2<f32> {
    let broad = wind_time.z * 1.15 + phase;
    return wind_time.xy * (0.036 + 0.014 * sin(broad));
}

@vertex fn impostor_vertex(
    @builtin(vertex_index) vid: u32,
    inst: ImpostorInstanceInput,
) -> ImpostorVarying {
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

    let eye = view.camera_xyz_time.xyz;
    let to_eye = normalize(eye - world_pivot);
    let up_ref = select(vec3<f32>(0.0, 1.0, 0.0), vec3<f32>(1.0, 0.0, 0.0), abs(to_eye.y) > 0.99);
    let bb_right = normalize(cross(up_ref, to_eye));
    let bb_up = cross(to_eye, bb_right);

    let radius = half_extent * scale * 1.35;
    let world_corner = world_pivot + (bb_right * corner.x + bb_up * corner.y) * radius;

    var out: ImpostorVarying;
    out.position = view.view_proj * vec4<f32>(world_corner, 1.0);
    out.world_pos = world_corner;
    out.model0 = inst.model0;
    out.model1 = inst.model1;
    out.model2 = inst.model2;
    out.model3 = inst.model3;
    out.phase_flags = inst.phase_flags;
    out.view_indices = inst.view_indices;
    out.view_weights = inst.view_weights;
    return out;
}

fn impostor_load_tile(tile: vec4<f32>, uv: vec2<f32>) -> vec2<i32> {
    let local_px = clamp(vec2<i32>(floor(uv * tile.zw)), vec2<i32>(0), vec2<i32>(tile.zw) - vec2<i32>(1));
    return vec2<i32>(tile.xy) + local_px;
}

struct ImpostorSurface {
    albedo: vec3<f32>,
    coverage: f32,
    world_normal: vec3<f32>,
    world_pos: vec3<f32>,
    prev_world_pos: vec3<f32>,
}

fn impostor_evaluate(input: ImpostorVarying) -> ImpostorSurface {
    let scale = max(input.phase_flags.w, 1e-4);
    let inv_scale2 = 1.0 / (scale * scale);
    let rot_scale = mat3x3<f32>(input.model0.xyz, input.model1.xyz, input.model2.xyz);
    let inv_rot = transpose(rot_scale) * inv_scale2;
    let origin = input.model3.xyz;

    let pivot_m = impostor_table.pivot_half_extent.xyz;
    let sway_curr = impostor_coarse_sway(impostor_table.current_wind, input.phase_flags.x);
    let sway_pivot = vec3<f32>(sway_curr.x, 0.0, sway_curr.y) * 0.5;

    let local_eye = inv_rot * (view.camera_xyz_time.xyz - origin - sway_pivot);
    let local_pos = inv_rot * (input.world_pos - origin - sway_pivot);
    let ray_dir = normalize(local_pos - local_eye);

    let indices = array<u32, 3>(input.view_indices.x, input.view_indices.y, input.view_indices.z);
    let weights = array<f32, 3>(input.view_weights.x, input.view_weights.y, input.view_weights.z);

    var cov_sum = 0.0;
    var albedo_sum = vec3<f32>(0.0);
    var normal_sum = vec3<f32>(0.0);
    var surf_sum = vec3<f32>(0.0);

    for (var k = 0u; k < 3u; k = k + 1u) {
        let w = weights[k];
        if w <= 0.001 { continue; }
        let entry = impostor_table.views[indices[k]];
        let v_dir = entry.direction_extent_x.xyz;
        let ext_x = entry.direction_extent_x.w;
        let v_right = entry.right_extent_y.xyz;
        let ext_y = entry.right_extent_y.w;
        let v_up = entry.up_depth_near.xyz;
        let d_near = entry.up_depth_near.w;
        let d_far = entry.depth_far_pad.x;
        let tile = entry.tile_xywh;

        let denom = dot(ray_dir, v_dir);
        if abs(denom) < 1e-4 { continue; }
        let t0 = dot(pivot_m - local_eye, v_dir) / denom;
        let p0 = local_eye + t0 * ray_dir;
        let rel0 = p0 - pivot_m;
        var u = dot(rel0, v_right) / ext_x + 0.5;
        var v = 0.5 - dot(rel0, v_up) / ext_y;
        if u < 0.0 || u > 1.0 || v < 0.0 || v > 1.0 { continue; }

        let px0 = impostor_load_tile(tile, vec2<f32>(u, v));
        var col = textureLoad(impostor_colour, px0, 0);
        var dat = textureLoad(impostor_data, px0, 0);

        if col.a > 0.01 {
            let d0 = mix(d_near, d_far, dat.a);
            let t1 = dot(pivot_m - d0 * v_dir - local_eye, v_dir) / denom;
            let p1 = local_eye + t1 * ray_dir;
            let rel1 = p1 - pivot_m;
            let u1 = dot(rel1, v_right) / ext_x + 0.5;
            let v1 = 0.5 - dot(rel1, v_up) / ext_y;
            if u1 >= 0.0 && u1 <= 1.0 && v1 >= 0.0 && v1 <= 1.0 {
                let px1 = impostor_load_tile(tile, vec2<f32>(u1, v1));
                let col1 = textureLoad(impostor_colour, px1, 0);
                if col1.a > 0.01 {
                    col = col1;
                    dat = textureLoad(impostor_data, px1, 0);
                    u = u1;
                    v = v1;
                }
            }
            let d_final = mix(d_near, d_far, dat.a);
            let surf_local = pivot_m
                + v_right * ((u - 0.5) * ext_x)
                + v_up * ((0.5 - v) * ext_y)
                - v_dir * d_final;
            let n_raw = dat.rgb * 2.0 - vec3<f32>(1.0);
            let n_len = length(n_raw);
            let n_local = select(v_dir, n_raw / n_len, n_len > 1e-4);
            let contrib = w * col.a;
            cov_sum += contrib;
            albedo_sum += col.rgb * contrib;
            normal_sum += n_local * contrib;
            surf_sum += surf_local * contrib;
        }
    }

    var result: ImpostorSurface;
    result.coverage = cov_sum;
    if cov_sum <= 1e-4 {
        return result;
    }
    let inv_cov = 1.0 / cov_sum;
    result.albedo = albedo_sum * inv_cov;
    let n_local = normalize(normal_sum);
    let surf_local = surf_sum * inv_cov;
    let height_frac = clamp(surf_local.y / max(2.0 * pivot_m.y, 0.1), 0.0, 1.0);
    let model = mat4x4<f32>(input.model0, input.model1, input.model2, input.model3);
    let base_world = (model * vec4<f32>(surf_local, 1.0)).xyz;
    result.world_pos = base_world + vec3<f32>(sway_curr.x, 0.0, sway_curr.y) * height_frac;
    let sway_prev = impostor_coarse_sway(impostor_table.previous_wind, input.phase_flags.x);
    result.prev_world_pos = base_world + vec3<f32>(sway_prev.x, 0.0, sway_prev.y) * height_frac;
    result.world_normal = normalize(rot_scale * n_local);
    return result;
}

fn impostor_vertex_output(input: ImpostorVarying, surf: ImpostorSurface) -> VertexOutput {
    var vout: VertexOutput;
    vout.position = input.position;
    vout.uv = vec2<f32>(0.5, 0.5);
    vout.material = 0u;
    vout.normal = surf.world_normal;
    vout.world_position = surf.world_pos;
    vout.current_clip = view.unjittered_view_proj * vec4<f32>(surf.world_pos, 1.0);
    if input.phase_flags.y > 0.5 && impostor_table.previous_wind.w > 0.5 {
        vout.history_valid = 1u;
        vout.clip_delta = view.previous_view_proj * vec4<f32>(surf.prev_world_pos, 1.0) - vout.current_clip;
    } else {
        vout.history_valid = 0u;
        vout.clip_delta = vec4<f32>(0.0);
    }
    return vout;
}

// `packed_colour` is the planting's unorm8 RGB as a whole number.
fn impostor_material(albedo: vec3<f32>, packed_colour: f32) -> MaterialRecord {
    var mat = materials[0];
    let plant_colour = unpack4x8unorm(u32(packed_colour)).rgb;
    mat.base = vec4<f32>(albedo * impostor_table.colour_roughness.rgb * plant_colour, 1.0);
    mat.surface = vec4<f32>(1.0, impostor_table.colour_roughness.w, 0.0, 0.0);
    return mat;
}

@fragment fn impostor_fragment(input: ImpostorVarying) -> OpaqueFragmentOutput {
    if plant_dissolved(input.position.xy, unpack2x16unorm(input.view_indices.w)) { discard; }
    let surf = impostor_evaluate(input);
    let cutoff = max(input.phase_flags.z, impostor_table.current_wind.w);
    if surf.coverage < cutoff { discard; }
    let vout = impostor_vertex_output(input, surf);
    let receiver = unshadowed_receiver(vout);
    let colour = shade_material(vout, receiver, true, false, impostor_material(surf.albedo, input.view_weights.w), surf.world_normal);
    return opaque_fragment_output(vout, colour);
}

@fragment fn impostor_shadowed_fragment(input: ImpostorVarying) -> OpaqueFragmentOutput {
    if plant_dissolved(input.position.xy, unpack2x16unorm(input.view_indices.w)) { discard; }
    let surf = impostor_evaluate(input);
    let cutoff = max(input.phase_flags.z, impostor_table.current_wind.w);
    if surf.coverage < cutoff { discard; }
    let vout = impostor_vertex_output(input, surf);
    let receiver = forward_shadow_receiver(vout);
    let colour = shade_material(vout, receiver, true, true, impostor_material(surf.albedo, input.view_weights.w), surf.world_normal);
    return opaque_fragment_output(vout, colour);
}
