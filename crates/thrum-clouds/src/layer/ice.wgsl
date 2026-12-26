// High ice: thin cirrus far above the heaps, drawn as one sheet. It is too thin to shade itself, so a
// view ray meets it once. Ice sends most light on ahead, and a little more at 22 degrees from the
// Sun, where the halo stands.
const ICE_ALTITUDE: f32 = 7800.0;
// One period of the sheet's noise, in metres.
const ICE_PERIOD: f32 = 52000.0;

// Optical depth straight up. Fibres lie along the wind up there, which bends and frays them, and
// broad regions have none.
fn cloud_ice_depth(at: vec2<f32>, footprint: f32) -> f32 {
    let p = at / ICE_PERIOD;
    let level = erosion_mip(footprint, ICE_PERIOD / 128.0);
    // Half of the sky has no ice, and its first read says so.
    let broad = textureSampleLevel(shape_noise, noise_sampler, vec3(p.x, 0.11, p.y), level).r;
    let share = smoothstep(0.42, 0.78, broad);
    if share <= 0.0 { return 0.0; }
    let bend = textureSampleLevel(shape_noise, noise_sampler, vec3(p.x * 2.0, 0.37, p.y * 2.0), level + 1.0).ar - 0.5;
    let q = p + 0.045 * bend;
    let comb = textureSampleLevel(shape_noise, noise_sampler, vec3(q.x * 2.0, 0.63, q.y * 9.0), level + 1.5).r;
    let fray = textureSampleLevel(shape_noise, noise_sampler, vec3(q.x * 7.0, 0.27, q.y * 25.0), level + 3.0).r;
    let fibre = smoothstep(0.30, 0.85, 0.62 * comb + 0.38 * fray);
    return cloud.high.x * share * (0.10 + 0.90 * fibre);
}

// Its light and what it lets through, with how far off it is. No ice gives a distance of zero.
fn cloud_high_ice(camera: vec3<f32>, ray: vec3<f32>, spread: f32) -> CloudIce {
    var ice = CloudIce(vec3(0.0), 1.0, 0.0);
    if cloud.high.x <= 0.0 || ray.y <= 0.015 || camera.y > ICE_ALTITUDE - 100.0 { return ice; }
    // The sheet follows the ground's curve, so it comes down to the horizon.
    let rise = 6371000.0 * ray.y;
    let distance = 2.0 * 6371000.0 * (ICE_ALTITUDE - camera.y)
        / (rise + sqrt(rise * rise + 2.0 * 6371000.0 * (ICE_ALTITUDE - camera.y)));
    let world = camera + ray * distance;
    let fade = smoothstep(0.015, 0.09, ray.y);
    let depth = fade * cloud_ice_depth(world.xz - cloud.high.yz, distance * spread / max(ray.y, 0.1))
        / max(ray.y, 0.22);
    if depth <= 0.0005 { return ice; }
    let sun = sun_irradiance(vec3(world.x, ICE_ALTITUDE, world.z));
    let cosine = dot(ray, atmosphere.sun_lux.xyz);
    let angle = degrees(acos(clamp(cosine, -1.0, 1.0)));
    let halo = 0.05 * smoothstep(20.8, 22.0, angle) * exp(-max(0.0, angle - 22.0) / 2.6);
    let ahead = min(0.55 * cloud_ice_lobe(0.82, cosine) + 0.45 * cloud_ice_lobe(0.25, cosine), 0.9);
    let hidden = 1.0 - exp(-depth);
    ice.light = hidden * (sun * (ahead + halo) + 1.1 * cloud_ambient[0].rgb);
    ice.transmittance = 1.0 - hidden;
    ice.distance = distance;
    return ice;
}

struct CloudIce {
    light: vec3<f32>,
    transmittance: f32,
    distance: f32,
}

fn cloud_ice_lobe(g: f32, cosine: f32) -> f32 {
    let shape = 1.0 + g * g - 2.0 * g * cosine;
    return (1.0 - g * g) / (4.0 * PI * shape * sqrt(shape));
}
