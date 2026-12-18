struct GroundOptics {
    droplet: vec4<f32>, // forward share, broad weight, broad mean cosine, mean cosine
    phase: array<f32, GROUND_PHASE_ENTRIES>,
}

// The last channel holds the depth contributed by the ground rows alone.
fn ground_sun_depths(point: vec3<f32>, surface: f32) -> vec4<f32> {
    let size = vec3<f32>(textureDimensions(ground_band_light));
    let region = ground_light_window.region;
    let uv = ((point.xz - region.xy) / (region.zw - region.xy) * (size.xy - 1.0) + 0.5) / size.xy;
    let edge = min(point.xz - region.xy, region.zw - point.xz);
    let w = ground_cubic(min(edge.x, edge.y) / ground_light_window.top_border.y);
    let fraction = clamp((point.y - surface) / ground_light_window.top_border.x, 0.0, 1.0);
    let layer = (fraction * (size.z - 1.0) + 0.5) / size.z;
    let band = textureSampleLevel(ground_band_light, noise_sampler, vec3(uv, layer), 0.0);
    let bottom = textureSampleLevel(ground_band_light, noise_sampler, vec3(uv, 0.5 / size.z), 0.0).r;
    let depths = vec4(band.r, max(band.r, bottom), band.b, band.a);
    if w >= 1.0 && fraction < 1.0 { return depths; }
    let cloud = cloud_window_depths(point, point.y, ground_frame.upper_heights).xy;
    let share = select(w, 0.0, fraction >= 1.0);
    return mix(vec4(cloud, 1.0, 0.0), depths, share);
}

fn ground_sky_limit(ray: vec3<f32>, true_sun: vec3<f32>) -> vec4<f32> {
    // Diffuse hemisphere averages include the glowing side of twilight.
    // Above a dark horizon that average can light droplets more than the
    // local sky. Limit their ambient source to the same azimuth at twilight.
    let weight = 1.0 - smoothstep(0.04, 0.11, true_sun.y);
    if weight == 0.0 || ground_frame.has_active_rows == 0u { return vec4(0.0); }
    let count = 35u - 3u;
    let turn = fract(atan2(ray.z, ray.x) / 6.28318530718 + 1.0) * f32(count);
    let lower = u32(turn) % count;
    let upper = (lower + 1u) % count;
    let sky = mix(cloud_ambient[lower + 2u].rgb, cloud_ambient[upper + 2u].rgb, fract(turn));
    return vec4(0.85 * sky, weight);
}

// A shallow bank can lose light through both boundaries before
// another wide deflection. Average the collision probability over
// each hemisphere with two Gauss-Legendre directions in mu = cos(theta).
fn mist_collision(vertical:vec2<f32>, broad:f32)->f32{
    let distance = broad * vertical;
    let openings = exp(-distance * 4.7320508) + exp(-distance * 1.2679492);
    return 1.0 - 0.25 * (openings.x + openings.y);
}

// Density, vertical escape, sunlight reaching the sample and ambient
// light are properties of the same parcel for both observers. Only the
// scattering angle and the view of its lit boundary change.
fn ground_kernel(row: u32, ray: vec3<f32>, true_sun: vec3<f32>, depths: vec2<f32>,
                 distance: f32, transmission: f32, gain: f32) -> f32 {
    let angle = dot(ray - true_sun, ray - true_sun) * 0.25;
    let phase_index = sqrt(sqrt(clamp(angle, 0.0, 1.0))) * f32(GROUND_PHASE_ENTRIES - 1u);
    let lo = min(u32(phase_index), GROUND_PHASE_ENTRIES - 2u);
    let angles = vec4(ground_incidence(), -ray.y, 0.0, 1.0);
    let droplet = ground_phase[row].droplet;
    let first = mix(ground_phase[row].phase[lo], ground_phase[row].phase[lo+1u], phase_index-f32(lo));
    let phases = vec3(first, cloud_hg_phase(angle, droplet.w * droplet.z), 1.0);
    var beam = 0.0;
    if ground_rows[row].row.rolling.y == 2.0 {
        beam = exp(-droplet.y * depths.x) * (first + phases.y * gain);
    } else {
        beam = cloud_solar_beam(phases, depths.x, droplet.xyz);
    }
    let diffuse = cloud_solar_diffuse(depths.xy, angles, -log(transmission),
        cloud_boundary_weight(distance), droplet.xyz, droplet.w);
    return beam + diffuse;
}

// The last member holds the response along the virtual eye ray.
struct GroundPair {
    main: GroundLight,
    reflected: f32,
}

fn ground_pair(point: vec3<f32>, ray: vec3<f32>, true_sun: vec3<f32>, distance: f32,
               transmission: f32, coarse: bool, sky_limit: vec4<f32>,
               virtual_eye: vec4<f32>) -> GroundPair {
    var reflected = 0.0;
    let surface = ground_surface(point.xz);
    var result = GroundLight(0.0, 0.0, vec3(0.0), 1.0);
    var depths = vec3(0.0);
    for (var row = 0u; row < arrayLength(&ground_rows); row++) {
        let fog = ground_rows[row].row;
        // Keep the full signal for rolling mist, even on the Sun grid.
        // The regional overview can use the prescribed bank's mean.
        let use_mean = coarse && fog.rolling.y == 0.0 && all(fog.noise_stretch == vec2(1.0));
        let local = ground_row(point, surface, row, use_mean);
        if local.x == 0.0 { continue; }
        if result.extinction == 0.0 {
            depths = ground_sun_depths(point, surface.x).xyz;
            result.surface_visibility = depths.z;
        }
        let droplet = ground_phase[row].droplet;
        var gain = 0.0;
        if fog.rolling.y == 2.0 { gain = mist_collision(local.yz, droplet.y); }
        let kernel = ground_kernel(row, ray, true_sun, depths.xy, distance, transmission, gain);
        if virtual_eye.w > 0.0 {
            let offset = point - virtual_eye.xyz;
            let bounce = offset / max(length(offset), 1e-6);
            reflected += local.x * ground_kernel(row, bounce, true_sun, depths.xy, distance, transmission, gain);
        }
        let ambient_depth = 0.75 * (1.0 - droplet.w) * local.yz;
        result.extinction += local.x;
        result.solar_kernel += local.x * kernel;
        result.ambient += local.x * (cloud_ambient[0].rgb / (1.0 + ambient_depth.x)
                                  + cloud_ambient[1].rgb / (1.0 + ambient_depth.y));
    }
    if sky_limit.w > 0.0 && result.extinction > 0.0 {
        // At night the droplets receive diffuse light from the whole sky,
        // and that incident source is dimmer than a direct view of the horizon.
        let night = 1.0 - smoothstep(-0.27, -0.12, true_sun.y);
        let horizon = sky_limit.rgb * result.extinction;
        let ceiling = horizon * mix(1.0, 0.18, night);
        let floor = horizon * (0.10 * night);
        let twilight_ambient = clamp(result.ambient, floor, ceiling);
        result.ambient = mix(result.ambient, twilight_ambient, sky_limit.w);
    }
    return GroundPair(result, reflected);
}

fn ground_light(point: vec3<f32>, ray: vec3<f32>, true_sun: vec3<f32>,
                distance: f32, transmission: f32, coarse: bool, sky_limit: vec4<f32>) -> GroundLight {
    return ground_pair(point, ray, true_sun, distance, transmission, coarse, sky_limit, vec4(0.0)).main;
}

fn ground_near_weight(distance: f32) -> f32 {
    return 1.0 - cloud_smooth((distance - GROUND_RAMP_START_M) /
                             (CLOUD_RAMP_END_M - GROUND_RAMP_START_M));
}
