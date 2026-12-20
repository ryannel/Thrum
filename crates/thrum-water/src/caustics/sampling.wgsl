// Water ownership stays in world space when the irradiance window moves.
fn caustic_column(
    point: vec2<f32>, bounds: vec4<f32>, outside: vec4<f32>, columns: texture_2d<f32>,
) -> vec4<f32> {
    if bounds.z == 0.0 { return outside; }
    let uv = (point - bounds.xy) / bounds.zw;
    if any(uv < vec2(0.0)) || any(uv >= vec2(1.0)) { return outside; }
    let size = vec2<f32>(textureDimensions(columns));
    return textureLoad(columns, vec2<i32>(uv * size), 0);
}

fn caustic_border(point: vec2<f32>, window: vec4<f32>) -> f32 {
    let uv = (point - window.xy) / window.z;
    let edge = min(min(uv.x, 1.0 - uv.x), min(uv.y, 1.0 - uv.y));
    return smoothstep(0.0, 0.125, edge);
}

// The near rise shares storage with the global map. It cannot grant
// ownership. Taper it to zero over the same border as the focused light.
fn caustic_height(
    point: vec2<f32>, level: f32, window: vec4<f32>, scale: u32, columns: texture_2d<f32>,
) -> f32 {
    if window.w == 0.0 { return level; }
    let border = caustic_border(point, window);
    if border == 0.0 { return level; }
    let side = textureDimensions(columns).x >> scale;
    let q = (point - window.xy) * (f32(side) / window.z) - 0.5;
    let p = vec2<i32>(floor(q));
    let end = vec2<i32>(i32(side) - 1);
    let lo = max(p, vec2(0));
    let hi = min(p + vec2(1), end);
    let f = fract(q);
    let a = textureLoad(columns, lo, 0).y;
    let b = textureLoad(columns, vec2(hi.x, lo.y), 0).y;
    let c = textureLoad(columns, vec2(lo.x, hi.y), 0).y;
    let d = textureLoad(columns, hi, 0).y;
    return level + border * mix(mix(a, b, f.x), mix(c, d, f.x), f.y);
}

// Classify at the receiver. The rays forming the ladder already include
// wave height in their offsets, so keep its coordinates on the mean plane.
// For a wave falling toward the Sun, interpolate the zero of the depth
// between the receiver and a first exit on the local horizontal plane.
struct CausticPath {
    depth: f32,
    exit: vec3<f32>,
    rung_depth: f32,
    rung_point: vec2<f32>,
}

fn caustic_path(
    point: vec3<f32>, sun: vec3<f32>, level: f32, window: vec4<f32>,
    scale: u32, columns: texture_2d<f32>,
) -> CausticPath {
    let height = caustic_height(point.xz, level, window, scale, columns);
    let depth = height - point.y;
    if depth <= 0.0 { return CausticPath(depth, point, 0.0, point.xz); }
    let mean = water_sun_exit(point, level, sun);
    let first = water_sun_exit(point, height, sun);
    let far = caustic_height(first.xz, level, window, scale, columns);
    var surface = far;
    if far < height {
        surface = point.y + depth * (depth / (depth + (height - far)));
    }
    let exit = water_sun_exit(point, surface, sun);
    return CausticPath(depth, exit, level - point.y, mean.xz);
}

// The ladder is addressed at the surface exit of the mean refracted ray.
// A sample outside the window has unit irradiance.
fn caustic_field_at(
    path: CausticPath, footprint: f32, window: vec4<f32>,
    field: texture_2d_array<f32>, filtered: sampler, active_rungs: u32,
) -> f32 {
    let exit = path.rung_point;
    let depth = path.rung_depth;
    let uv = (exit - window.xy) / window.z;
    let border = caustic_border(exit, window);
    if border == 0.0 || depth <= 0.0 { return 1.0; }
    let layers = f32(textureNumLayers(field));
    let last = f32(min(textureNumLayers(field), max(active_rungs, 1u)) - 1u);
    let ladder = clamp(2.0 * log2(depth / 0.25), 0.0, layers - 1.0);
    let rung = min(ladder, last);
    let first = floor(rung);
    let cell = window.z / f32(textureDimensions(field).x);
    // Below the deepest active rung, the light focused deeper spreads wider.
    // Read the last rung coarser by the depth ratio (each rung is a factor of
    // sqrt 2 in depth), so fewer rungs give a softer net of light at depth
    // rather than a sharper, shallower one. With every rung active it is zero.
    let beyond = 0.5 * (ladder - rung);
    let mip = log2(max(1.0, footprint / cell)) + beyond;
    let a = textureSampleLevel(field, filtered, uv, i32(first), mip).r;
    let b = textureSampleLevel(field, filtered, uv, i32(ceil(rung)), mip).r;
    let shallow = min(path.depth / 0.25, 1.0);
    return 1.0 + border * shallow * (mix(a, b, fract(rung)) - 1.0);
}
