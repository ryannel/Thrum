// Radiance at a hit: one closest-hit ray shaded from the instance's reflection
// colour and triangle normal under the scene's lent environment products.
//
// Expects the scene's EnvironmentProducts at group 0 and these bindings at
// group __HIT_RADIANCE_GROUP__. Callers prepend `enable wgpu_ray_query;`.

struct RayHitRecord {
    color: vec3<f32>,
    normal_offset: u32,
    emission: vec3<f32>,
    // One where the mesh closes no volume, so its back is no sign of being inside it.
    sheet: u32,
}

struct RayHitConfig {
    view_proj: mat4x4<f32>,
    // x: trace_sun_shadow (1 or 0), y: lamps, z: reserved, w: reserved.
    flags: vec4<u32>,
    // Six lanes a lamp: place and reach, candela and the cone, as LocalSource in synthetic.wgsl,
    // then the axes of the lamp's own body.
    lamps: array<vec4<f32>, 96>,
}

struct RayHitRadiance {
    hit: bool,
    distance: f32,
    radiance: vec3<f32>,
}

struct RayHitRaw {
    hit: bool,
    front_face: bool,
    sheet: bool,
    distance: f32,
    radiance: vec3<f32>,
}

const RAY_HIT_CAST_SHADOW_MASK: u32 = 1u;
const RAY_HIT_REFLECTED_MASK: u32 = 4u;
const RAY_HIT_NO_NORMALS: u32 = 0xffffffffu;
const RAY_HIT_INV_PI: f32 = 0.31830988618;
// Shadow ray lift at the end of a long ray: 64 float steps prevents far-ridge
// self-shadowing speckle while keeping contact and ridge silhouettes tight.
const RAY_HIT_SHADOW_LIFT_STEPS: f32 = 64.0;
// How wide a patch a ray of a gather stands for, to its length: 64 rays share a sphere. And the
// widest that a lamp's light is spread over, to the lamp's reach.
const RAY_HIT_GATHER_SPREAD: f32 = 0.25;
const RAY_HIT_LAMP_SPREAD: f32 = 0.125;

// Shared surface origin lift (8 float steps) offered to callers drawn after
// opaque geometry so their rays clear the surface they leave.
fn ray_hit_origin_lift(point: vec3<f32>, normal: vec3<f32>, distance: f32) -> vec3<f32> {
    let magnitude = max(
        max(max(abs(point.x), abs(point.y)), abs(point.z)),
        max(distance, 1000.0),
    );
    let spacing = bitcast<f32>(bitcast<u32>(magnitude) + 1u) - magnitude;
    return point + normal * (8.0 * spacing);
}

fn ray_hit_unpack_normal(packed: u32) -> vec3<f32> {
    let oct = unpack2x16snorm(packed);
    var n = vec3<f32>(oct.x, oct.y, 1.0 - abs(oct.x) - abs(oct.y));
    let t = max(-n.z, 0.0);
    n.x += select(t, -t, n.x >= 0.0);
    n.y += select(t, -t, n.y >= 0.0);
    return normalize(n);
}

struct RayHitSurface {
    normal: vec3<f32>,
    front_face: bool,
}

fn ray_hit_surface(hit: RayIntersection, normal_offset: u32, ray_dir: vec3<f32>) -> RayHitSurface {
    var world_n = vec3<f32>(0.0, 1.0, 0.0);
    var front_face = hit.front_face;
    if normal_offset != RAY_HIT_NO_NORMALS {
        let local_n = ray_hit_unpack_normal(ray_hit_normals[normal_offset + hit.primitive_index]);
        // world_to_object holds M^{-1} in columns 0..3; vec * mat3x3 computes (M^{-1})^T * local_n.
        let inv_linear = mat3x3<f32>(
            hit.world_to_object[0],
            hit.world_to_object[1],
            hit.world_to_object[2],
        );
        let transformed = local_n * inv_linear;
        let len_sq = dot(transformed, transformed);
        if len_sq > 1e-20 {
            world_n = transformed * inverseSqrt(len_sq);
            front_face = dot(world_n, ray_dir) <= 0.0;
        }
    }
    if dot(world_n, ray_dir) > 0.0 {
        world_n = -world_n;
    }
    return RayHitSurface(world_n, front_face);
}

fn ray_hit_sun_visibility(hit_point: vec3<f32>, world_normal: vec3<f32>, ray_distance: f32, sun_dir: vec3<f32>) -> f32 {
    if ray_hit_config.flags.x == 0u {
        return 1.0;
    }
    let magnitude = max(
        max(max(abs(hit_point.x), abs(hit_point.y)), abs(hit_point.z)),
        max(ray_distance, 1000.0),
    );
    let spacing = bitcast<f32>(bitcast<u32>(magnitude) + 1u) - magnitude;
    let shadow_origin = hit_point + world_normal * (RAY_HIT_SHADOW_LIFT_STEPS * spacing);
    var shadow_query: ray_query;
    let flags = RAY_FLAG_FORCE_OPAQUE | RAY_FLAG_TERMINATE_ON_FIRST_HIT;
    rayQueryInitialize(
        &shadow_query,
        ray_hit_structure,
        RayDesc(flags, RAY_HIT_CAST_SHADOW_MASK, 0.0, 1e9, shadow_origin, sun_dir),
    );
    while rayQueryProceed(&shadow_query) {}
    return select(
        1.0,
        0.0,
        rayQueryGetCommittedIntersection(&shadow_query).kind != RAY_QUERY_INTERSECTION_NONE,
    );
}

// Metal cannot assign a ray query again, so each ray has a call of its own.
fn ray_hit_lamp_blocked(origin: vec3<f32>, toward: vec3<f32>, reach: f32) -> bool {
    var query: ray_query;
    let flags = RAY_FLAG_FORCE_OPAQUE | RAY_FLAG_TERMINATE_ON_FIRST_HIT;
    rayQueryInitialize(
        &query,
        ray_hit_structure,
        RayDesc(flags, RAY_HIT_CAST_SHADOW_MASK, 0.0, reach, origin, toward),
    );
    while rayQueryProceed(&query) {}
    return rayQueryGetCommittedIntersection(&query).kind != RAY_QUERY_INTERSECTION_NONE;
}

fn ray_hit_lamp_body(lamp: u32) -> mat3x3<f32> {
    let first = lamp * 6u + 3u;
    return mat3x3<f32>(
        ray_hit_config.lamps[first].xyz,
        ray_hit_config.lamps[first + 1u].xyz,
        ray_hit_config.lamps[first + 2u].xyz,
    );
}

// Whether a hit is on a lamp's own body, whose light the lamp already gives.
fn ray_hit_on_lamp(hit_point: vec3<f32>) -> bool {
    for (var i = 0u; i < ray_hit_config.flags.y; i += 1u) {
        let offset = hit_point - ray_hit_config.lamps[i * 6u].xyz;
        let depth = lamp_body_depth(ray_hit_lamp_body(i), offset);
        if depth > 0.0 && depth <= 1.02 { return true; }
    }
    return false;
}

// The light of the scene's lamps on a hit. Each one in reach costs a shadow ray. `patch_radius` is
// that of the surface round the hit that the ray stands for. A lamp just off a wall lights a small
// bright spot, which few rays would find, so its light is spread over the patch: a lamp further
// from the wall sends it the same light.
fn ray_hit_lamp_irradiance(hit_point: vec3<f32>, world_normal: vec3<f32>, patch_radius: f32) -> vec3<f32> {
    var sum = vec3<f32>(0.0);
    for (var i = 0u; i < ray_hit_config.flags.y; i += 1u) {
        let place = ray_hit_config.lamps[i * 6u];
        let source = ray_hit_config.lamps[i * 6u + 1u];
        let cone = ray_hit_config.lamps[i * 6u + 2u];
        let offset = place.xyz - hit_point;
        let distance_squared = dot(offset, offset);
        let facing = dot(offset, world_normal);
        if distance_squared >= place.w * place.w || facing <= 0.0 { continue; }
        let distance = sqrt(distance_squared);
        let toward = offset / distance;
        let beam = clamp(cone.w - dot(cone.xyz, toward), 0.0, 1.0);
        if beam <= 0.0 { continue; }
        let clear = distance - lamp_body_exit(ray_hit_lamp_body(i), toward) - 0.002;
        if clear > 0.0 && ray_hit_lamp_blocked(hit_point + world_normal * 0.002, toward, clear) { continue; }
        let radial = distance / place.w;
        let fade = max(0.0, 1.0 - radial * radial * radial * radial);
        let widest = min(patch_radius, place.w * RAY_HIT_LAMP_SPREAD);
        let spread = widest * widest;
        sum += source.rgb * (beam * beam * fade * fade * sqrt(facing * facing + spread)
            / (sqrt(distance_squared + spread) * max(distance_squared + spread, 0.01)));
    }
    return sum;
}

// Trace one closest-hit ray against reflected instances and return the lit
// physical radiance (unscaled by environment_storage_scale) plus front-face flag,
// hazed by the air along the ray. A gather of diffuse light does not see the lamps' own bodies,
// whose light it takes at each hit instead.
fn ray_hit_radiance_raw(origin: vec3<f32>, direction: vec3<f32>, reach: f32, gather: bool) -> RayHitRaw {
    var query: ray_query;
    rayQueryInitialize(
        &query,
        ray_hit_structure,
        RayDesc(RAY_FLAG_FORCE_OPAQUE, RAY_HIT_REFLECTED_MASK, 0.0, reach, origin, direction),
    );
    while rayQueryProceed(&query) {}
    let hit = rayQueryGetCommittedIntersection(&query);
    if hit.kind == RAY_QUERY_INTERSECTION_NONE {
        return RayHitRaw(false, true, false, reach, vec3<f32>(0.0));
    }
    let record = ray_hit_records[hit.instance_index];
    let hit_point = origin + direction * hit.t;
    let surface_hit = ray_hit_surface(hit, record.normal_offset, direction);
    let world_normal = surface_hit.normal;
    let sun_dir = environment_sun_direction();
    let ndotl = max(dot(world_normal, sun_dir), 0.0);
    var direct = vec3<f32>(0.0);
    if ndotl > 0.0 {
        let sun_vis = ray_hit_sun_visibility(hit_point, world_normal, hit.t, sun_dir);
        if sun_vis > 0.0 {
            direct = sun_irradiance(hit_point) * ray_hit_cloud_factor(hit_point) * (ndotl * sun_vis);
        }
    }
    // LIGHTING WP2 (ruling 2): indirect light at a hit comes from the scene's
    // composed indirect-light query by position (probe volume when active,
    // environment_diffuse otherwise).
    let indirect = ray_hit_indirect_irradiance(hit_point, world_normal);
    let patch_radius = select(0.0, hit.t * RAY_HIT_GATHER_SPREAD, gather);
    let lamps = ray_hit_lamp_irradiance(hit_point, world_normal, patch_radius);
    let surface = record.color * RAY_HIT_INV_PI * (direct + lamps + indirect)
        + select(vec3<f32>(0.0), record.emission, !gather || !ray_hit_on_lamp(hit_point));
    let clip = ray_hit_config.view_proj * vec4<f32>(hit_point, 1.0);
    let aerial_uv = select(
        vec2<f32>(0.5, 0.5),
        clamp(
            clip.xy / max(clip.w, 1e-6) * vec2<f32>(0.5, -0.5) + vec2<f32>(0.5, 0.5),
            vec2<f32>(0.0),
            vec2<f32>(1.0),
        ),
        clip.w > 0.0,
    );
    let aerial = aerial_sample(hit.t, aerial_uv);
    let hazed = aerial.transmission * surface
        + aerial_radiance(aerial.scatter.rgb)
        + vec3<f32>(aerial.night);
    return RayHitRaw(true, surface_hit.front_face, record.sheet != 0u, hit.t, hazed);
}

// Trace one closest-hit ray against reflected instances and return the lit
// radiance in the scene target's storage encoding, hazed by the air along the ray.
fn ray_hit_radiance(origin: vec3<f32>, direction: vec3<f32>, reach: f32) -> RayHitRadiance {
    let raw = ray_hit_radiance_raw(origin, direction, reach, false);
    return RayHitRadiance(raw.hit, raw.distance, raw.radiance * environment_storage_scale());
}
