// The unseen continuation of the bed reflects light from submerged scenery
// in this frame's gather. A few isolated texels can flash the whole ceiling
// green as leaves cross them. Pool a patch in each third of the lower view.
const BED_STEP = 0.0625;
const BED_LOW = -1.0;
const BED_HIGH = BED_LOW + f32(LENS_GROUP - 1u) * BED_STEP;
const BED_WIDTH = 0.90 / f32(BED_COLUMNS);
var<workgroup> bed_taps: array<vec4<f32>, 128>;

fn gather_bed_column(column: u32, lane: u32) {
    for (var i = lane; i < 128u; i += LENS_GROUP) {
        let grid = vec2<f32>(f32(i % 16u), f32(i / 16u));
        let uv = vec2(0.05 + BED_WIDTH * f32(column), 0.65)
            + (grid + 0.5) * vec2(BED_WIDTH / 16.0, 0.30 / 8.0);
        let hit = gather_at(uv);
        var tap = vec4(0.0, 0.0, 0.0, 1e30);
        if hit.distance > 0.0 && !registered_source(hit) {
            let light = textureLoad(gathered_radiance, gather_texel(hit.pixel), 0).rgb;
            tap = vec4(light, hit.point.y - view.camera_xyz_time.y);
        }
        bed_taps[i] = tap;
    }
    workgroupBarrier();

    // Each lane tabulates the light and coverage for one surface height.
    // A texel must be submerged at both ends of an interpolation interval.
    let height = BED_LOW + f32(lane) * BED_STEP;
    var sum = vec4(0.0);
    for (var i = 0u; i < 128u; i++) {
        let tap = bed_taps[i];
        let depth = height - tap.w;
        let weight = smoothstep(0.01, 0.08, depth - BED_STEP);
        let loss = exp(-optics.downwelling_mirror.xyz * max(0.0, depth));
        sum += vec4(tap.rgb * loss, 1.0) * weight;
    }
    lens_write.bed[BED_COLUMNS * lane + column] = sum / 128.0;
}

fn gathered_bed_light(world: vec3<f32>, target_u: f32) -> vec3<f32> {
    let height = world.y - view.camera_xyz_time.y;
    let index = clamp((height - BED_LOW) / BED_STEP, 0.0, f32(LENS_GROUP - 1u));
    let lo = u32(index);
    let hi = min(lo + 1u, LENS_GROUP - 1u);
    var sum = vec4(0.0);
    var coverage = 0.0;
    for (var i = 0u; i < BED_COLUMNS; i++) {
        let sample = mix(lens_history.bed[BED_COLUMNS * lo + i],
            lens_history.bed[BED_COLUMNS * hi + i], fract(index));
        let dx = (0.05 + BED_WIDTH * (f32(i) + 0.5) - target_u) / 0.45;
        sum += sample * (0.35 + 0.65 * exp(-dx * dx));
        coverage += sample.w;
    }
    if sum.w <= 0.0 { return vec3(0.0); }
    let deep = exp(-optics.downwelling_mirror.xyz * max(0.0, height - BED_HIGH));
    let support = smoothstep(0.0, 0.25, coverage / f32(BED_COLUMNS))
        * smoothstep(BED_LOW - BED_STEP, BED_LOW, height);
    return sum.rgb * deep * (support / (sum.w * environment_storage_scale()));
}
