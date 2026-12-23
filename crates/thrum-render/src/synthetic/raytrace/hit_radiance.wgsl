// Radiance at a hit: one closest-hit ray shaded from the instance's reflection
// colour and triangle normal under the scene's lent environment products.
//
// Expects the scene's EnvironmentProducts at group 0 and these bindings at
// group __HIT_RADIANCE_GROUP__. Callers prepend `enable wgpu_ray_query;`.

struct RayHitRecord {
    color: vec3<f32>,
    normal_offset: u32,
    emission: vec3<f32>,
    padding: u32,
}

struct RayHitConfig {
    view_proj: mat4x4<f32>,
    // x: trace_sun_shadow (1 or 0), y: reserved, z: reserved, w: reserved.
    flags: vec4<u32>,
}

struct RayHitRadiance {
    hit: bool,
    distance: f32,
    radiance: vec3<f32>,
}

struct RayHitRaw {
    hit: bool,
    front_face: bool,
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

// Trace one closest-hit ray against reflected instances and return the lit
// physical radiance (unscaled by environment_storage_scale) plus front-face flag,
// hazed by the air along the ray.
fn ray_hit_radiance_raw(origin: vec3<f32>, direction: vec3<f32>, reach: f32) -> RayHitRaw {
    var query: ray_query;
    rayQueryInitialize(
        &query,
        ray_hit_structure,
        RayDesc(RAY_FLAG_FORCE_OPAQUE, RAY_HIT_REFLECTED_MASK, 0.0, reach, origin, direction),
    );
    while rayQueryProceed(&query) {}
    let hit = rayQueryGetCommittedIntersection(&query);
    if hit.kind == RAY_QUERY_INTERSECTION_NONE {
        return RayHitRaw(false, true, reach, vec3<f32>(0.0));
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
    let surface = record.color * RAY_HIT_INV_PI * (direct + indirect) + record.emission;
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
    return RayHitRaw(true, surface_hit.front_face, hit.t, hazed);
}

// Trace one closest-hit ray against reflected instances and return the lit
// radiance in the scene target's storage encoding, hazed by the air along the ray.
fn ray_hit_radiance(origin: vec3<f32>, direction: vec3<f32>, reach: f32) -> RayHitRadiance {
    let raw = ray_hit_radiance_raw(origin, direction, reach);
    return RayHitRadiance(raw.hit, raw.distance, raw.radiance * environment_storage_scale());
}
