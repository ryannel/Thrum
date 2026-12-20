// Test the sea's ownership before either side of the interface is
// shaded. A hollow has to reject depth even if a path returns no light.
fn inside_hull(world: vec3<f32>) -> bool {
    // Exact world-space bounds, independent of gather resolution and reflection reach.
    var cavities = optics.trace_budget.w;
    while cavities != 0u {
        let slot = firstTrailingBit(cavities);
        let bounds = optics.bodies[slot];
        let q = bitcast<vec4<f32>>(optics.sources[slot]);
        let v_local = world - bounds.low.xyz;
        let inside = v_local + 2.0 * cross(q.xyz, cross(q.xyz, v_local) + q.w * v_local);
        if all(abs(inside) <= bounds.high.xyz) { return true; }
        cavities &= cavities - 1u;
    }
    return false;
}

fn column_loss(downward: f32) -> vec3<f32> { return optics.extinction_sight.xyz / downward + optics.downwelling_mirror.xyz; }
fn sheet_extinction()->vec3<f32> {return optics.extinction_sight.xyz;}
fn sheet_transmission(metres:f32) -> vec3<f32> {return exp(-optics.extinction_sight.xyz*metres);}
const OPTICS_ENABLED: bool = true;
@group(1) @binding(3) var gathered_radiance: texture_2d<f32>;
@group(1) @binding(4) var gathered_distance: texture_2d<f32>;

struct OpticalPaths {
    reflected: vec3<f32>,
    behind: vec3<f32>,
    transmission: vec3<f32>,
    scatter: vec3<f32>,
    edge_depth: f32,
    mirror_coverage: f32,
    mirror: i32,
}

struct GatherHit {
    point: vec3<f32>,
    distance: f32,
    pixel: vec2<u32>,
    edge: f32,
}

fn empty_hit() -> GatherHit {
    return GatherHit(vec3(0.0), 0.0, vec2(0u), 0.0);
}

fn gather_depth(pixel: vec2<u32>) -> f32 {
    if !optics_source(pixel) { return 0.0; }
    return textureLoad(gathered_distance, pixel, 0).x;
}

fn gather_point(pixel: vec2<u32>, distance: f32) -> vec3<f32> {
    let near_point = optics_unproject(optics_uv(pixel), 1.0);
    let camera = view.camera_xyz_time.xyz;
    let direction = normalize(near_point.xyz - camera * near_point.w);
    return camera + direction * distance;
}

fn gather_at(uv: vec2<f32>) -> GatherHit {
    if any(uv < vec2(0.0)) || any(uv >= vec2(1.0)) { return empty_hit(); }
    let pixel = vec2<u32>(uv * view_aux.viewport_inv_viewport.xy);
    let distance = gather_depth(pixel);
    if distance <= 0.0 { return empty_hit(); }
    let sides = min(uv, 1.0 - uv);
    let edge = smoothstep(0.0, 0.05, min(sides.x, sides.y));
    return GatherHit(gather_point(pixel, distance), distance, pixel, edge);
}

fn hit_light(hit: GatherHit) -> vec3<f32> {
    return textureLoad(gathered_radiance, gather_texel(hit.pixel), 0).rgb / environment_storage_scale();
}

// Slab interval in metres along the surface ray. Handle parallel axes without 0/0.
fn box_interval(origin: vec3<f32>, ray: vec3<f32>, body: OpticsBody, range: vec2<f32>) -> vec2<f32> {
    var result = range;
    for (var axis = 0u; axis < 3u; axis++) {
        let d = ray[axis];
        let low = body.low[axis] - origin[axis];
        let high = body.high[axis] - origin[axis];
        if abs(d) < 0.000001 {
            if low > 0.0 || high < 0.0 { return vec2(1.0, 0.0); }
        } else {
            let t = vec2(low, high) / d;
            result = vec2(max(result.x, min(t.x, t.y)), min(result.y, max(t.x, t.y)));
        }
    }
    return result;
}

fn in_box(point: vec3<f32>, body: OpticsBody) -> bool {
    return all(point >= body.low.xyz - 0.025) && all(point <= body.high.xyz + 0.025);
}
