// Ground-only replay. The production shader packs cumulative nodes; this
// kernel integrates the complete ray directly and writes one f32 per column.
@group(0) @binding(0) var<uniform> p: Params;
@group(0) @binding(1) var columns: texture_2d_array<f32>;
@group(0) @binding(2) var optical: texture_2d_array<f32>;
@group(0) @binding(3) var expected: texture_storage_2d<r32float, write>;
@group(0) @binding(4) var<storage, read> current_rows: array<u32>;
@group(0) @binding(9) var shape: texture_3d<f32>;
@group(0) @binding(10) var shape_sampler: sampler;

@group(0) @binding(11) var<storage, read> weather_profiles: array<u32>;
@group(0) @binding(12) var<storage, read> weather_volume: WeatherVolumeView;

fn extinction_at(point: vec3<f32>) -> f32 {
    let uv = point / 6400.0 + vec3(p.erosion.y, 0.0, p.erosion.z);
    var thresholds = vec2(0.0);
    if WEATHER_SHARED_KEYS {
        thresholds = plume_thresholds(point, shape, shape_sampler, p.puff_noise, p.volume.z, p.erosion.w);
    } else {
        thresholds.x = weather_threshold(point, shape, shape_sampler, p.puff_noise, p.volume.z, p.erosion.x, false);
    }
    return procedural_density(point, p.erosion.w, p.weather, shape, shape_sampler,
        uv, p.bank_noise, p.physical.w, p.erosion.x, p.volume.xy, thresholds).x;
}

@compute @workgroup_size(8, 8)
fn replay(@builtin(global_invocation_id) id: vec3<u32>) {
    if any(id.xy >= vec2<u32>(u32(p.origin.w))) || current_rows[id.y] == 0u { return; }
    let column = (vec2<f32>(id.xy) + 0.5) * p.origin.z;
    let bottom = p.physical.x;
    let top = p.physical.y;
    let spacing = (top - bottom) / f32(p.rows.z - 1u);
    let ray_step = 40.0 * p.direction.y;
    let subdivisions = u32(ceil(spacing / ray_step));
    let count = (p.rows.z - 1u) * subdivisions;
    var integral = 0.0;
    for (var i = count; i > 0u; i--) {
        let sample_index = i - 1u;
        let start = f32(sample_index % subdivisions) * ray_step;
        let step = max(0.0, min(ray_step, spacing - start));
        let offset = f32(sample_index / subdivisions) * spacing + start + 0.5 * step;
        let height = top - offset;
        let point = column + p.direction.xz * (height - bottom) / p.direction.y;
        integral += extinction_at(vec3(point.x, height, point.y)) * step / p.direction.y;
    }
    textureStore(expected, vec2<i32>(id.xy), vec4(min(65504.0, integral)));
}
