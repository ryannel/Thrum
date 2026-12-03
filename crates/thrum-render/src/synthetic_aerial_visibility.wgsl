// Terrain-shadowed aerial perspective. The Sun shadow-height map holds, per
// column, the height below which caster terrain hides the Sun's centre (R) and
// the distance to that caster (G). Only the Sun's single-scattered part of each
// ray interval is attenuated; multiple scattering stays (sky light still reaches
// shadowed air).
@group(0) @binding(4) var air_shadow: texture_2d<f32>;

const AIR_INTERVALS: u32 = 8u;

fn air_sun_visibility(point: vec3<f32>) -> f32 {
    let l = light.direction_to_light.xyz;
    let flat = length(l.xz);
    if shadows.horizon.x <= 0.0 || flat < 1e-4 { return 1.0; }
    let clip = shadows.height_view_proj * vec4(point.x, 0.0, point.z, 1.0);
    let uv = vec2(clip.x * 0.5 + 0.5, 0.5 - clip.y * 0.5);
    if any(uv < vec2(0.0)) || any(uv > vec2(1.0)) { return 1.0; }
    let last = vec2<i32>(textureDimensions(air_shadow)) - 1;
    let grid = clamp(uv * vec2<f32>(last + 1) - 0.5, vec2(0.0), vec2<f32>(last));
    let lo = vec2<i32>(grid);
    let hi = min(lo + 1, last);
    let f = fract(grid);
    let a = textureLoad(air_shadow, lo, 0).rg;
    let b = textureLoad(air_shadow, vec2(hi.x, lo.y), 0).rg;
    let c = textureLoad(air_shadow, vec2(lo.x, hi.y), 0).rg;
    let d = textureLoad(air_shadow, hi, 0).rg;
    let weights = vec4((1.0-f.x)*(1.0-f.y), f.x*(1.0-f.y), (1.0-f.x)*f.y, f.x*f.y);
    // Empty columns have no caster. Reconstruct height and distance only
    // from the covered support, then fade its occlusion into the empty air.
    let heights = vec4(a.x, b.x, c.x, d.x);
    let valid_weights = select(vec4(0.0), weights, heights > vec4(-1e29));
    let support = dot(valid_weights, vec4(1.0));
    if support <= 0.0 { return 1.0; }
    // The common normalization cancels in the angular margin. Classify
    // both solar limbs before paying for the fractional disk integral.
    let rise = point.y * support - dot(valid_weights, heights);
    let distance = max(dot(valid_weights, vec4(a.y, b.y, c.y, d.y)), shadows.horizon.w * support);
    let numerator = rise * flat * flat;
    let radius = distance * SUN_TAN_RADIUS;
    if numerator >= radius { return 1.0; }
    let coverage = min(support, 1.0);
    if numerator <= -radius { return 1.0 - coverage; }
    return 1.0 - coverage * (1.0 - disk_above(numerator / radius));
}
