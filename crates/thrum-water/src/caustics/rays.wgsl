@group(2) @binding(40) var<storage, read> caustic_rays: array<vec4<f32>>;
@group(2) @binding(41) var<storage, read_write> prepared_caustic_rays: array<vec4<f32>>;

fn caustic_grid_scale(rung: u32) -> u32 {
    let rung_scale = u32(rung >= HALF_RESOLUTION_START) + u32(rung >= QUARTER_RESOLUTION_START);
    return max(rung_scale, caustic_draw.quality.x);
}

fn caustic_width(scale: u32) -> u32 {
    return (512u >> scale) + 33u;
}

const CAUSTIC_RAY_OFFSETS = array(0u, 545u * 545u, 545u * 545u + 289u * 289u, 545u * 545u + 289u * 289u + 161u * 161u);

fn caustic_rest(vertex: u32, scale: u32, spacing: f32) -> vec2<f32> {
    let width = caustic_width(scale);
    let node = vec2(vertex % width, vertex / width);
    return (vec2<f32>(node) - 16.0) * spacing;
}

@compute @workgroup_size(64)
fn prepare_caustic_rays(
    @builtin(global_invocation_id) id: vec3<u32>,
    @builtin(num_workgroups) groups: vec3<u32>,
) {
    let first = caustic_grid_scale(0u);
    let last = caustic_grid_scale(caustic_draw.quality.y - 1u);
    let index = id.x + id.y * groups.x * 64u + CAUSTIC_RAY_OFFSETS[first];
    if index >= CAUSTIC_RAY_OFFSETS[last + 1u] { return; }
    let scale = u32(index >= CAUSTIC_RAY_OFFSETS[1]) + u32(index >= CAUSTIC_RAY_OFFSETS[2]);
    if caustic_draw.window.w == 0.0 {
        prepared_caustic_rays[index] = vec4(0.0);
        return;
    }
    let spacing = caustic_draw.window.z / f32(512u >> scale);
    let rest = caustic_rest(index - CAUSTIC_RAY_OFFSETS[scale], scale, spacing);
    let point = caustic_draw.window.xy + rest;
    let row = surface_pixel(point, caustic_slot(point));
    if !row.owned {
        prepared_caustic_rays[index] = vec4(0.0);
        return;
    }
    let field = field_at(point, spacing, row);
    let wake = wake_at(point, 0.0);
    let slope = field.slope.xy + wake.yz;
    let du = vec3(1.0 + field.slope.z, slope.x, field.slope.w);
    let dv = vec3(field.slope.w, slope.y, 1.0 + field.velocity.w);
    let normal = normalize(cross(dv, du));
    let sun = caustic_draw.sun.xyz;
    let offset = water_sun_slope(water_sun_beam(sun, normal));
    let mean = water_mean_sun_slope(sun);
    prepared_caustic_rays[index] = vec4(
        field.displacement.xz + offset * (field.displacement.y + wake.x),
        offset - mean,
    );
}
