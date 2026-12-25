// Radiance at a hit: one closest-hit ray shaded from the reflection colour and face normal of what
// it meets, under the scene's lent environment products.
//
// Expects the scene's EnvironmentProducts at group 0, and `ray_first` and `ray_blocked` from what
// answers a ray on this device: hardware.wgsl or compute/trace.wgsl.

struct RayHitConfig {
    view_proj: mat4x4<f32>,
    // x: trace_sun_shadow (1 or 0), y: lamps, z: the node a shader's rays start from, w: reserved.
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

// What a ray meets first, whoever answers it.
struct RayMet {
    hit: bool,
    front_face: bool,
    // The mesh closes no volume, so its back is no sign of being inside it.
    sheet: bool,
    // What it gives off is the light of a lamp in there.
    lamp: bool,
    // How it moves from picture to picture (RayMotion).
    motion: u32,
    distance: f32,
    // Of the face, on the side the ray came from.
    normal: vec3<f32>,
    color: vec3<f32>,
    emission: vec3<f32>,
}

struct RayHitRaw {
    hit: bool,
    front_face: bool,
    sheet: bool,
    distance: f32,
    radiance: vec3<f32>,
    // The luminance that lamps and glowing things give, and that has bounced before. Neither has the
    // air in front of it.
    lamps: f32,
    bounced: f32,
    motion: u32,
}

const RAY_HIT_CAST_SHADOW_MASK: u32 = 1u;
const RAY_HIT_REFLECTED_MASK: u32 = 4u;
// Where the flags of a thing hold its motion.
const RAY_MOTION_SHIFT: u32 = 16u;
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
    return select(1.0, 0.0, ray_blocked(shadow_origin, sun_dir, 1e9));
}

fn ray_hit_lamp_body(lamp: u32) -> mat3x3<f32> {
    let first = lamp * 6u + 3u;
    return mat3x3<f32>(
        ray_hit_config.lamps[first].xyz,
        ray_hit_config.lamps[first + 1u].xyz,
        ray_hit_config.lamps[first + 2u].xyz,
    );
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
        if clear > 0.0 && ray_blocked(hit_point + world_normal * 0.002, toward, clear) { continue; }
        let radial = distance / place.w;
        let fade = max(0.0, 1.0 - radial * radial * radial * radial);
        let widest = min(patch_radius, place.w * RAY_HIT_LAMP_SPREAD);
        let spread = widest * widest;
        sum += source.rgb * (beam * beam * fade * fade * sqrt(facing * facing + spread)
            / (sqrt(distance_squared + spread) * max(distance_squared + spread + source.w, 0.01)));
    }
    return sum;
}

// Trace one closest-hit ray against reflected instances and return the lit
// physical radiance (unscaled by environment_storage_scale) plus front-face flag,
// hazed by the air along the ray. A gather of diffuse light leaves out what a lamp's own body gives
// off: that light reaches every surface from the lamp itself, and a ray in some hundred that met so
// small and bright a thing would flash.
fn ray_hit_radiance_raw(origin: vec3<f32>, direction: vec3<f32>, reach: f32, gather: bool) -> RayHitRaw {
    let met = ray_first(origin, direction, reach);
    if !met.hit {
        return RayHitRaw(false, true, false, reach, vec3<f32>(0.0), 0.0, 0.0, 0u);
    }
    // A gather takes no light from the inside of a solid, so none is worked out.
    if gather && !met.front_face && !met.sheet {
        return RayHitRaw(true, false, false, met.distance, vec3<f32>(0.0), 0.0, 0.0, met.motion);
    }
    let hit_point = origin + direction * met.distance;
    let world_normal = met.normal;
    let sun_dir = environment_sun_direction();
    let ndotl = max(dot(world_normal, sun_dir), 0.0);
    var direct = vec3<f32>(0.0);
    if ndotl > 0.0 {
        let sun_vis = ray_hit_sun_visibility(hit_point, world_normal, met.distance, sun_dir);
        if sun_vis > 0.0 {
            direct = sun_irradiance(hit_point) * ray_hit_cloud_factor(hit_point) * (ndotl * sun_vis);
        }
    }
    // From the probe volume where the scene has one, and from the open sky elsewhere.
    let indirect = ray_hit_indirect_irradiance(hit_point, world_normal, origin);
    let patch_radius = select(0.0, met.distance * RAY_HIT_GATHER_SPREAD, gather);
    let lamps = ray_hit_lamp_irradiance(hit_point, world_normal, patch_radius);
    let glow = select(met.emission, vec3<f32>(0.0), gather && met.lamp);
    let surface = met.color * RAY_HIT_INV_PI * (direct + lamps + indirect) + glow;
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
    let aerial = aerial_sample(met.distance, aerial_uv);
    let hazed = aerial.transmission * surface
        + aerial_radiance(aerial.scatter.rgb)
        + vec3<f32>(aerial.night);
    let reflects = met.color * RAY_HIT_INV_PI;
    let luminance = vec3<f32>(0.2126, 0.7152, 0.0722);
    return RayHitRaw(true, met.front_face, met.sheet, met.distance, hazed,
        dot(reflects * lamps + glow, luminance), dot(reflects * indirect, luminance), met.motion);
}

// Trace one closest-hit ray against reflected instances and return the lit
// radiance in the scene target's storage encoding, hazed by the air along the ray.
fn ray_hit_radiance(origin: vec3<f32>, direction: vec3<f32>, reach: f32) -> RayHitRadiance {
    let raw = ray_hit_radiance_raw(origin, direction, reach, false);
    return RayHitRadiance(raw.hit, raw.distance, raw.radiance * environment_storage_scale());
}
