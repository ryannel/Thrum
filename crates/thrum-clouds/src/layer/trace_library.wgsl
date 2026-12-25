// Multi-scale relief in the light of billows, from the `cloud billow detail` quality knob.
// It changes how a cloud is lit and never what is cloud.
var<private> cloud_billow_detail: bool = false;

@group(2) @binding(11) var shape_noise: texture_3d<f32>;
@group(2) @binding(12) var detail_noise: texture_3d<f32>;

// The share of a clear day's light on the ground, set by the entry points that draw a sky.
var<private> cloud_ground: f32 = 1.0;

fn cloud_density(point:vec3<f32>,footprint:f32)->f32 {
    let placed = select(0.0, cloud_placed(point, footprint).x, cloud.density_profile.y != 0.0);
    return cloud_full_column(point, footprint).x + placed;
}

fn cloud_ray_interval(point: vec3<f32>, ray: vec3<f32>) -> vec2<f32> {
    let offset = vec3(cloud.volume.x, 0.0, cloud.volume.y);
    let weather = weather_ray_interval(point + offset, ray, cloud.bank_noise.w);
    let placed = cloud_placed_interval(point, ray);
    // Both densities are sampled in every visited span. When the spans touch,
    // merge them so the march can sample past the intervening boundary.
    if placed.x <= weather.y && weather.x <= placed.y {
        return vec2(min(weather.x, placed.x), max(weather.y, placed.y));
    }
    return select(weather, placed, placed.x < weather.x);
}

// The view march's empty-space bounds: the sparse levels' page tables, one
// entry for each brick crossed, or the formation bounds for the formation-walk
// diagnostic and the attribution's formation arm (5). `distance` and `spread`
// give the read's footprint along the ray.
fn cloud_view_interval(point: vec3<f32>, ray: vec3<f32>, distance: f32, spread: f32) -> vec2<f32> {
    if weather_formation_walk() || cloud_march_arm == 5u {
        return cloud_ray_interval(point, ray);
    }
    let offset = vec3(cloud.volume.x, 0.0, cloud.volume.y);
    let weather = weather_page_interval(point + offset, ray, cloud.bank_noise.w, distance, spread);
    let placed = cloud_placed_interval(point, ray);
    if placed.x <= weather.y && weather.x <= placed.y {
        return vec2(min(weather.x, placed.x), max(weather.y, placed.y));
    }
    return select(weather, placed, placed.x < weather.x);
}

fn cloud_full_column(point: vec3<f32>, footprint: f32) -> vec4<f32> {
    let detail_uv = point / 800.0 + vec3(cloud.noise.z, 0.0, cloud.noise.w);
    // The weather volume's heaped density ignores the detail noise, so only
    // the procedural column reads it.
    var detail = cloud.density_profile.x;
    if !cloud_march_removes(2u) && !cloud_volume_heaped(point) {
        detail = textureSampleLevel(detail_noise, noise_sampler, detail_uv, erosion_mip(footprint, 12.5)).r;
    }
    return cloud_column(point, footprint, detail, true);
}

fn cloud_plume_sky_rise(twilight: f32) -> vec3<f32> {
    let toward = mapping.path_border.xyz;
    return normalize(vec3(toward.x, mix(2.27, 0.66, twilight), toward.z));
}

fn cloud_plume_sky_reach(point: vec3<f32>, twilight: f32) -> f32 {
    return min(mix(940.0, 1260.0, twilight), max(0.0, cloud.heights.y - point.y) / cloud_plume_sky_rise(twilight).y);
}

// The broad sample's optical depth beyond the first local interval. It is
// free of the view sample's own extinction, so the local light cache holds it.
fn cloud_plume_sky_far(point: vec3<f32>, footprint: f32, twilight: f32) -> f32 {
    let rise = cloud_plume_sky_rise(twilight);
    let reach = cloud_plume_sky_reach(point, twilight);
    let front = min(180.0, reach);
    let tail = reach - front;
    let far_point = point + rise * (front + 0.5 * tail);
    let far_footprint = max(footprint, 0.22 * tail);
    let far = cloud_coarse_column(far_point, far_footprint).x
        + cloud_placed(far_point, far_footprint).x;
    return far * tail;
}

fn cloud_plume_sky_near(point: vec3<f32>, sigma: f32, twilight: f32, far: f32) -> vec2<f32> {
    let front = min(180.0, cloud_plume_sky_reach(point, twilight));
    let below = min(180.0, max(0.0, point.y - cloud.heights.x));
    return vec2(sigma * front + far, sigma * below);
}

// A short cone toward the brighter sky hemisphere. Take its broad sample
// beyond the first local interval so overlapping lobes can shelter each
// other. Both samples describe the same condensate as the view integral.
fn cloud_plume_sky_depths(point: vec3<f32>, footprint: f32, sigma: f32, twilight: f32) -> vec2<f32> {
    return cloud_plume_sky_near(point, sigma, twilight, cloud_plume_sky_far(point, footprint, twilight));
}

// A second incident direction distinguishes lateral horizon light from
// the higher sky. A shoulder can see one of them while the next lobe
// blocks the other. Resolve its local wall instead of scaling a single
// brightness value for the entire underside.
fn cloud_plume_high_sky(point: vec3<f32>, footprint: f32, sigma: f32, rise: vec3<f32>) -> f32 {
    let reach = min(680.0, max(0.0, cloud.heights.y - point.y) / rise.y);
    let front = min(85.0, reach);
    let rest = reach - front;
    let tap = point + rise * (front + 0.5 * rest);
    let spread = max(footprint, 0.22 * rest);
    let overhead = cloud_coarse_column(tap, spread).x + cloud_placed(tap, spread).x;
    let optical_depth = sigma * front + overhead * rest;
    let slope = (sigma - overhead) / max(sigma, 0.10 * cloud.physical.x);
    let shoulder = smoothstep(-0.28, 0.83, slope);
    return exp(-0.15 * optical_depth) * mix(0.42, 1.0, shoulder);
}

fn cloud_plume_ambient(depth: vec2<f32>, high_sky: f32, horizon: vec4<f32>, high_sky_light: vec4<f32>) -> vec3<f32> {
    let open = exp(-0.22 * depth.x);
    let hemispheric = cloud_ambient[0].rgb;
    // The thin horizon contributes to exposed sides. Cap its luminance
    // against the upper-sky integral to avoid a new apparent light source.
    let luminance = vec3(0.2126, 0.7152, 0.0722);
    let low_sky = 0.12 * horizon.rgb;
    let cap = 1.6 * dot(luminance, hemispheric);
    let side = low_sky * min(1.0, cap / max(dot(luminance, low_sky), 1e-8));
    // The high blue sky is still visible to some exposed surfaces when
    // the horizon stops lighting the foot of the bank. Use the same
    // direction as the upper-cloud depth probe. Its weight is limited
    // to the projected solid angle of the open patch.
    let upper = mix(1.30 * hemispheric, max(1.30 * hemispheric, 0.80 * high_sky_light.rgb), high_sky_light.w);
    let sky = 0.22 * hemispheric + high_sky * upper
        + open * mix(0.26 * hemispheric, side, horizon.w);
    let lower = cloud_ambient[1].rgb * (0.19 / (1.0 + depth.y));
    return sky + lower;
}

fn cloud_sun_depths(world:vec3<f32>,start_height:f32)->vec3<f32> {
    return cloud_window_depths(world,start_height,cloud.heights.xy);
}

// Replace one bounded interval on the committed Sun ray. The cache
// supplies the remaining ray from its endpoint and the thickness behind
// the view sample. The filtered taps avoid relighting microstructure.
fn cloud_plume_sun(point: vec3<f32>, world: vec3<f32>, footprint: f32, distance: f32, twilight: f32, refine: f32) -> vec2<f32> {
    let path = mapping.path_border.xyz;
    let local = (1.0 - smoothstep(15000.0, 28000.0, distance)) * refine;
    let extent = max(0.0, cloud.heights.y - point.y);
    let reach = local * min(mix(420.0, 1520.0, twilight), extent / path.y);
    var front = 0.0;
    if reach > 0.0 {
        // At grazing Sun the first bank spans much more of the light ray.
        // Spend the same three taps there, retaining the smallest material
        // footprint next to the view sample and widening the two rear taps.
        let bounds = mix(vec4(0.0, 1.0 / 3.0, 2.0 / 3.0, 1.0),
                         vec4(0.0, 0.13, 0.42, 1.0), twilight) * reach;
        for (var tap = 0u; tap < 3u; tap++) {
            let step = bounds[tap + 1u] - bounds[tap];
            let at = point + path * (bounds[tap] + 0.5 * step);
            let tap_footprint = max(footprint, 0.5 * step);
            front += step * (cloud_coarse_column(at, tap_footprint).x + cloud_placed(at, tap_footprint).x);
        }
    }
    let end = world + path * reach;
    var tail = cloud_sun_depths(end, world.y);
    // At low Sun, a vertical shift projects far across the key plane
    // and samples unrelated banks. Filter the projected footprint of
    // this sample at the same two heights along neighbouring Sun rays.
    let filtered = twilight * refine;
    if filtered > 0.0 {
        let forward = normalize(path.xz);
        let across = vec2(-forward.y, forward.x);
        let key_interval = mapping.middle.z / f32(textureDimensions(sun_middle).x);
        let radius = max(footprint, 0.57 * key_interval) * filtered;
        let diagonal = radius * (0.85 * forward + 0.53 * across);
        let offset = vec3(diagonal.x, 0.0, diagonal.y);
        let lower = cloud_sun_depths(end - offset, world.y);
        let upper = cloud_sun_depths(end + offset, world.y);
        tail = mix(tail, 0.5 * (lower + upper), 0.72 * filtered);
    }
    let toward = front + tail.x;
    return vec2(toward, toward + max(0.0, tail.y - tail.z));
}

// Fast, billow-resolving Sun path for the sparse valley sky at low Sun.
// The first two taps read full density to carve crowns, rims and crevices;
// the outer four taps read coarse lobe density across up to 3.2 km of the
// grazing chord and hand off at the exact endpoint to the shared Sun-path
// product with grazing key-plane filtering.
fn cloud_valley_low_local(distance: f32, refine: f32) -> f32 {
    return (1.0 - smoothstep(24000.0, 52000.0, distance)) * refine;
}

// The grazing chord's full length at a point, before the view's weight.
fn cloud_valley_low_reach(point: vec3<f32>, twilight: f32) -> f32 {
    let extent = max(0.0, cloud.heights.y - point.y);
    return min(mix(900.0, 3200.0, twilight), extent / mapping.path_border.y);
}

// The local optical depth toward the Sun over the first `reach` metres.
fn cloud_valley_low_front(point: vec3<f32>, footprint: f32, reach: f32) -> f32 {
    let path = mapping.path_border.xyz;
    var front = 0.0;
    if reach > 0.0 {
        let bounds = array<f32, 7>(0.0, 0.03, 0.09, 0.21, 0.42, 0.68, 1.0);
        for (var tap = 0u; tap < 6u; tap++) {
            let start = bounds[tap] * reach;
            let step = (bounds[tap + 1u] - bounds[tap]) * reach;
            let at = point + path * (start + 0.5 * step);
            if tap < 2u {
                front += step * cloud_density(at, max(footprint, 0.28 * step));
            } else {
                let tap_footprint = max(footprint, 0.5 * step);
                front += step * (cloud_coarse_column(at, tap_footprint).x + cloud_placed(at, tap_footprint).x);
            }
        }
    }
    return front;
}

// The Sun path beyond the local chord, filtered across the key plane.
fn cloud_valley_low_tail(world: vec3<f32>, end: vec3<f32>, footprint: f32, filtered: f32) -> vec3<f32> {
    let path = mapping.path_border.xyz;
    var tail = cloud_sun_depths(end, world.y);
    if filtered > 0.0 {
        let forward = normalize(path.xz);
        let across = vec2(-forward.y, forward.x);
        let key_interval = mapping.middle.z / f32(textureDimensions(sun_middle).x);
        let radius = max(footprint, 0.57 * key_interval) * filtered;
        let diagonal = radius * (0.85 * forward + 0.53 * across);
        let offset = vec3(diagonal.x, 0.0, diagonal.y);
        let lower = cloud_sun_depths(end - offset, world.y);
        let upper = cloud_sun_depths(end + offset, world.y);
        tail = mix(tail, 0.5 * (lower + upper), 0.72 * filtered);
    }
    return tail;
}

fn cloud_valley_low_sun(point: vec3<f32>, world: vec3<f32>, footprint: f32, distance: f32,
                        twilight: f32, refine: f32) -> vec2<f32> {
    let reach = cloud_valley_low_local(distance, refine) * cloud_valley_low_reach(point, twilight);
    let front = cloud_valley_low_front(point, footprint, reach);
    let end = world + mapping.path_border.xyz * reach;
    let tail = cloud_valley_low_tail(world, end, footprint, twilight * refine);
    let toward = front + tail.x;
    return vec2(toward, toward + max(0.0, tail.y - tail.z));
}

// What the low-Sun source's local light taps give: their weight, the three
// sky probes and the broad sky sample beyond the first local interval.
struct CloudLowLight {
    weight: f32,
    probes: vec3<f32>,
    sky_far: f32,
}

fn cloud_valley_low_relief(distance: f32, transmission: f32) -> f32 {
    return (1.0 - smoothstep(26000.0, 52000.0, distance)) * smoothstep(0.004, 0.04, transmission);
}

fn cloud_valley_low_taps(point: vec3<f32>, footprint: f32, distance: f32, transmission: f32,
                         twilight: f32) -> CloudLowLight {
    let weight = cloud_valley_low_relief(distance, transmission);
    var light = CloudLowLight(weight, vec3(0.0), cloud_plume_sky_far(point, footprint, twilight));
    if weight > 0.0 {
        light.probes = cloud_sky_probes(point, footprint, 0.38);
    }
    return light;
}

// Unified multi-scale low-Sun, sunset, and twilight lighting for the sparse
// valley sky. Preserves the shared optical path: direct and multi-scale
// scatter decay smoothly over the committed Sun optical depth, the brightest
// thin rim stays within a few degrees of the Sun disc, and ambient sky/ground
// fill always attenuates with optical depth through the committed density.
fn cloud_valley_low_source(point: vec3<f32>, light: CloudLowLight,
                           solar: vec3<f32>, phases: vec3<f32>,
                           extinction: f32, sun_depth: f32, column_depths: vec2<f32>,
                           sun_alignment: f32, twilight: f32, distance: f32,
                           horizon_light: vec4<f32>, ray_sky: vec4<f32>) -> vec3<f32> {
    let relief_weight = light.weight;
    // Past the local light the sky is a guess: a heap's open flank, and under a
    // closed deck what the condensate above the sample lets through.
    let open = cloud_sky_open(vec3(0.0, column_depths.x, 0.0));
    var sky_access = min(0.34, open);
    var billow_relief = mix(0.25, 0.55, open);
    if relief_weight > 0.0 {
        let slope = (extinction - mix(light.probes.y, light.probes.z, 0.35)) / max(extinction, 0.10 * cloud.physical.x);
        let shoulder = smoothstep(-0.35, 0.72, slope);
        sky_access = mix(sky_access, light.probes.x, relief_weight);
        billow_relief = mix(billow_relief, shoulder, relief_weight);
    }
    let profile = clamp(extinction / cloud.physical.x, 0.0, 1.0);
    let fringe = 1.0 - smoothstep(0.035, 0.55, profile);
    var eff_sun_depth = sun_depth;
    var micro_relief = 0.5;
    if cloud_billow_detail {
        // Multi-scale air-frame Worley billow heights (broad, medium, fine) from
        // the sample's existing shape_noise fetch: separate nested lobes and folds
        // inside thick shaded bodies without extra reads or screen-space grain.
        let lobe = 0.44 * cloud_sample_billow.x + 0.38 * cloud_sample_billow.y + 0.18 * cloud_sample_billow.z;
        micro_relief = smoothstep(0.14, 0.86, lobe);
        let body_w = smoothstep(0.06, 0.35, profile);
        billow_relief = mix(billow_relief, billow_relief * 0.42 + micro_relief * 0.58, body_w);
        sky_access *= mix(1.0, mix(0.45, 1.35, micro_relief), body_w);
        // Local crevice self-shadowing inside thick bodies while preserving
        // translucent undersides where profile is lower.
        eff_sun_depth += smoothstep(0.28, 0.78, profile) * (1.0 - micro_relief) * 1.1;
    }
    let sky_depths = cloud_plume_sky_near(point, extinction, twilight, light.sky_far);
    let g = cloud.erosion.z;
    let depth_above = max(column_depths.x, sky_depths.x);
    let depth_below = max(column_depths.y, sky_depths.y);
    // Two-stream diffuse transmittance through the committed density field.
    let col_upper_t = 1.0 / (1.0 + 0.75 * (1.0 - g) * depth_above);
    let col_lower_t = 1.0 / (1.0 + 0.75 * (1.0 - g) * depth_below);
    let relief = mix(0.36, 1.34, billow_relief);

    // Keep the brightest thin rim within a few degrees of the Sun disc
    // (~2.3..7.2 deg) rather than a uniform 360-degree silhouette halo.
    let sun_rim = smoothstep(0.992, 0.9992, sun_alignment);
    let phase_cap = vec2(mix(0.040, 0.11, twilight * sun_rim),
                         mix(0.034, 0.044, twilight * sun_rim));
    let capped_xy = phases.xy
        * inverseSqrt(vec2(1.0) + (phases.xy / phase_cap) * (phases.xy / phase_cap));
    let beam = cloud_solar_beam(vec3(capped_xy, phases.z), eff_sun_depth, cloud.scattering.xyz);

    let thin_damp = 1.0 - mix(0.84, 0.18, sun_rim) * exp(-0.95 * eff_sun_depth) * fringe;
    // Concentrate sunset edge brightness on Sun-exposed protruding billows and
    // let sheltered perimeter fringes fall off so no uniform pale contour wraps
    // the shaded mass, while preserving the warm translucent underside.
    let sun_exposure = exp(-0.18 * eff_sun_depth);
    let rim_exposed = clamp(sun_exposure * (0.35 + 0.65 * micro_relief) + 0.55 * sun_rim, 0.0, 1.0);
    let edge_keep = select(1.0, mix(1.0, mix(0.28, 1.05, rim_exposed), fringe), cloud_billow_detail);

    // Multi-scale exponential scattering grades smoothly across grazing chords
    // (tau_sun = 0..60) without a cel-shaded contour step.
    let scatter = 0.0010
        + (0.015 * exp(-0.028 * eff_sun_depth) + 0.022 * exp(-0.13 * eff_sun_depth))
            * (0.18 + 0.82 * sky_access) * relief * edge_keep
        + 0.024 * exp(-0.48 * eff_sun_depth) * thin_damp * mix(0.55, 1.15, billow_relief);

    let hemispheric = cloud_ambient[0].rgb;
    let luminance = vec3(0.2126, 0.7152, 0.0722);
    let low_sky = 0.10 * horizon_light.rgb;
    let side_cap = 0.85 * dot(luminance, hemispheric);
    let side = low_sky * min(1.0, side_cap / max(dot(luminance, low_sky), 1e-8));
    let sun_open = exp(-0.26 * sky_depths.x) * col_upper_t;

    let local_sky = (0.14 + 0.78 * sky_access) * relief;
    let upper_factor = col_upper_t * mix(0.55, local_sky, relief_weight) * edge_keep;
    let lower_factor = col_lower_t
        * mix(0.35, (0.12 + 0.34 * sky_access) * mix(0.62, 1.18, billow_relief), relief_weight);
    let side_gate = select(
        mix(0.45, 1.15, billow_relief),
        mix(0.20, 1.15, billow_relief) * (0.25 + 0.75 * sun_exposure) * edge_keep,
        cloud_billow_detail,
    );
    var ambient = upper_factor * hemispheric
        + lower_factor * cloud_ground * cloud_ambient[1].rgb
        + sun_open * side * horizon_light.w * side_gate;

    // At twilight, cap distant/unlit ambient luminance against the local sky
    // along the view ray so horizon banks never glow cyan-cream above the sky.
    if ray_sky.w > 0.0 {
        let distant = smoothstep(18000.0, 42000.0, distance);
        let sky_cap = mix(0.72, 0.42, distant) * dot(luminance, ray_sky.rgb);
        let amb_lum = dot(luminance, ambient);
        let scale = min(1.0, sky_cap / max(amb_lum, 1e-8));
        ambient = mix(ambient, ambient * scale, ray_sky.w);
    }

    return solar * (beam * thin_damp + scatter) + ambient;
}

// Six balanced offsets in the plane across the Sun ray.
const SUN_FOOTPRINT = array(
    vec2(1.0,0.0), vec2(-0.5,0.8660254), vec2(-0.5,-0.8660254),
    vec2(-1.0,0.0), vec2(0.5,-0.8660254), vec2(0.5,0.8660254),
);

fn cloud_march_sun_depth(point:vec3<f32>,direction:vec3<f32>,reach:f32,
                         footprint:f32,near_step:f32)->f32 {
    var depth=0.0;
    var distance=0.0;
    // Resolve the nearby lobe, then grow the footprint across distant
    // condensate. The covered distance exceeds the cloud band at grazing Sun.
    for (var segment=0u; segment<56u && distance<reach; segment++) {
        let width=min(reach-distance,max(near_step,0.16*distance));
        depth+=cloud_density(point+direction*(distance+0.5*width),max(footprint,0.5*width))*width;
        distance+=width;
    }
    return depth;
}
// Integrate one short segment of the light ray inside the current bank.
// Return its actual length so the cached tail starts exactly at its end.
fn cloud_bank_segment(point: vec3<f32>, direction: vec3<f32>, reach: f32,
                      footprint: f32) -> vec2<f32> {
    let step = clamp(footprint * 0.65, 64.0, 210.0);
    var marched = 0.0;
    var depth = 0.0;
    var occupied_until = 0.0;
    for (var i = 0u; i < 56u && marched < reach && depth < 72.0; i++) {
        if marched >= occupied_until {
            let interval = cloud_ray_interval(point + direction * marched, direction);
            occupied_until = marched + interval.y;
            marched = min(reach, marched + interval.x);
            if interval.x == interval.y || marched >= reach { continue; }
        }
        let width = min(min(reach, occupied_until) - marched, max(step, 0.08 * marched));
        let sample = point + direction * (marched + 0.5 * width);
        let sample_footprint = max(footprint, 0.5 * width);
        depth += (cloud_coarse_column(sample, sample_footprint).x
                + cloud_placed(sample, sample_footprint).x) * width;
        marched += width;
    }
    return vec2(marched, depth);
}

struct CloudBankSun {
    beam_depth: f32,
    bank_depths: vec2<f32>,
}

// Estimate local sky access along a rising path across the bank. The near
// tap resolves billow-scale shoulders and cauliflower crevices; the outer tap
// gauges broader escape to open sky. Returns (near_density, near_tau, far_tau).
fn cloud_sky_depth(point: vec3<f32>, direction: vec3<f32>, footprint: f32) -> vec3<f32> {
    let reach = min(560.0, max(0.0, cloud.heights.y - point.y) / max(direction.y, 0.25));
    let front = min(72.0, reach);
    let tail = reach - front;
    let near = cloud_density(point + direction * (0.55 * front), max(footprint, 14.0));
    let far = cloud_coarse_column(point + direction * (front + 0.5 * tail),
                                  max(footprint, 0.26 * tail)).x;
    return vec3(near, near * front, far * tail);
}

fn cloud_sky_open(depth: vec3<f32>) -> f32 {
    let fine = exp(-0.34 * depth.y);
    let broad = exp(-0.18 * (depth.y + depth.z));
    return 0.42 * fine + 0.58 * broad;
}

// The three rising sky probes: escape toward open sky, then the mean and the
// smaller side neighbour density. In a sheltered recess all sky paths cross
// nearby material. On an exposed shoulder or protruding leeward billow at
// least one flank opens toward sky.
fn cloud_sky_probes(point: vec3<f32>, footprint: f32, lee_rise: f32) -> vec3<f32> {
    let direction = mapping.path_border.xyz;
    let across = vec3(direction.z, 0.0, -direction.x);
    let up = vec3(0.0, 0.58, 0.0);
    let directions = array(normalize(up + across), normalize(up - across),
        normalize(vec3(-direction.x, lee_rise, -direction.z)));
    var escape = 0.0;
    var near = vec3(0.0);
    for (var i = 0u; i < 3u; i++) {
        let depth = cloud_sky_depth(point, directions[i], footprint);
        escape += cloud_sky_open(depth) / 3.0;
        near[i] = depth.x;
    }
    return vec3(escape, (near.x + near.y + near.z) / 3.0, min(near.x, near.y));
}

// The view's weight on the daylight taps: full in the visible part of a
// near bank, none beyond 65 km.
fn cloud_daylight_local(distance: f32, transmission: f32) -> f32 {
    return (1.0 - smoothstep(35000.0, 65000.0, distance)) * smoothstep(0.025, 0.12, transmission);
}

// Resolve fine local sunward shoulders and crevices on the shared Sun ray:
// the optical depth over up to `limit` metres and the length marched, where
// the cached Sun product takes over.
fn cloud_daylight_sun_taps(point: vec3<f32>, footprint: f32, limit: f32) -> vec2<f32> {
    let direction = mapping.path_border.xyz;
    let extent = max(0.0, cloud.heights.y - point.y);
    let reach = min(limit, extent / direction.y);
    var marched = 0.0;
    var front = 0.0;
    for (var i = 0u; i < 6u && marched < reach && front < 42.0; i++) {
        let width = min(reach - marched, 24.0 + 0.56 * marched);
        let sample = point + direction * (marched + 0.5 * width);
        front += width * cloud_density(sample, max(footprint, 0.24 * width));
        marched += width;
    }
    return vec2(front, marched);
}

// A daylight sample's local light: its Sun optical depth without the ground
// medium, the weight of its local taps and their sky probes.
struct CloudDaylightLight {
    sun_depth: f32,
    local: f32,
    probes: vec3<f32>,
}

fn cloud_daylight_taps(point: vec3<f32>, world: vec3<f32>, footprint: f32, distance: f32,
                       transmission: f32) -> CloudDaylightLight {
    let local = cloud_daylight_local(distance, transmission);
    let taps = cloud_daylight_sun_taps(point, footprint, local * 820.0);
    let endpoint = world + mapping.path_border.xyz * taps.y;
    var light = CloudDaylightLight(taps.x + cloud_sun_depths(endpoint, endpoint.y).x, local, vec3(0.0));
    if local > 0.0 {
        light.probes = cloud_sky_probes(point, footprint, 0.35);
    }
    return light;
}

fn cloud_daylight_source(light: CloudDaylightLight, solar: vec3<f32>, phases: vec3<f32>,
                         extinction: f32, fog_depth: f32) -> vec3<f32> {
    var sun_depth = light.sun_depth + fog_depth;
    // Attenuate strong Mie forward-scatter phase peaks before exponential
    // solar attenuation so sunlit billow gradients (sun_depth = 0..4) remain
    // sculpted on close backlit banks without clipping SDR white.
    let phase_cap = vec2(0.042, 0.040);
    let capped_xy = phases.xy
        * inverseSqrt(vec2(1.0) + (phases.xy / phase_cap) * (phases.xy / phase_cap));

    var sky_access = 0.34;
    var billow_relief = 0.65;
    if light.local > 0.0 {
        let slope = (extinction - mix(light.probes.y, light.probes.z, 0.35)) / max(extinction, 0.10 * cloud.physical.x);
        let shoulder = smoothstep(-0.35, 0.72, slope);
        sky_access = mix(sky_access, light.probes.x, light.local);
        billow_relief = mix(billow_relief, shoulder, light.local);
    }
    let profile = clamp(extinction / cloud.physical.x, 0.0, 1.0);
    let fringe = 1.0 - smoothstep(0.035, 0.55, profile);
    if cloud_billow_detail {
        let lobe = 0.44 * cloud_sample_billow.x + 0.38 * cloud_sample_billow.y + 0.18 * cloud_sample_billow.z;
        let micro_relief = smoothstep(0.18, 0.82, lobe);
        let body_w = smoothstep(0.06, 0.35, profile);
        billow_relief = mix(billow_relief, billow_relief * 0.40 + micro_relief * 0.60, body_w);
        sky_access *= mix(1.0, mix(0.48, 1.32, micro_relief), body_w);
        sun_depth += body_w * (1.0 - micro_relief) * 1.4;
    }
    let beam = cloud_solar_beam(vec3(capped_xy, phases.z), sun_depth, cloud.scattering.xyz);
    // Damp unattenuated forward blowout on optically thin fringes so
    // background sky shows through the outer overhang.
    let thin_damp = 1.0 - 0.82 * exp(-0.9 * sun_depth) * fringe;
    // Keep exposed shoulders crisp and bright while modulating deeper scatter
    // and sky fill by local sky access and billow relief so sheltered recesses
    // and leeward undersides carve real cumulus depth.
    let relief = mix(0.38, 1.32, billow_relief);
    let scatter = 0.0014
        + (0.014 * exp(-0.032 * sun_depth) + 0.022 * exp(-0.15 * sun_depth)) * (0.20 + 0.80 * sky_access) * relief
        + 0.028 * exp(-0.52 * sun_depth) * thin_damp;
    let fringe_fill = select(0.62 + 0.38 * fringe, mix(0.76, 0.52, fringe), cloud_billow_detail);
    let sky_fill = (0.05 + 0.50 * sky_access * fringe_fill) * relief;
    let lower_fill = (0.04 + 0.16 * sky_access) * mix(0.65, 1.15, billow_relief);
    let ambient = sky_fill * cloud_ambient[0].rgb + lower_fill * cloud_ground * cloud_ambient[1].rgb;
    return solar * (beam * thin_damp + scatter) + ambient;
}

fn cloud_bank_sun(point: vec3<f32>, world: vec3<f32>, footprint: f32, distance: f32) -> CloudBankSun {
    let direction = mapping.path_border.xyz;
    let resolve = (1.0 - smoothstep(0.11, 0.23, direction.y))
        * (1.0 - smoothstep(260.0, 580.0, footprint));
    if resolve == 0.0 {
        // Keep the large Sun product as the tail. Replace its first short
        // segment with the occupied material at the view ray's footprint so
        // narrow shoulders do not inherit an entire coarse Sun texel's shade.
        let local = smoothstep(0.36, 0.64, direction.y)
            * (1.0 - smoothstep(16000.0, 26000.0, distance));
        let reach = local * min(180.0, max(0.0, cloud.heights.y - point.y) / direction.y);
        let end = world + direction * reach;
        let cached = cloud_sun_depths(end, end.y).xy;
        var beam = cached.x;
        if reach > 0.0 {
            beam += reach * cloud_density(point + direction * (0.5 * reach),
                max(footprint, 0.5 * reach));
        }
        return CloudBankSun(beam, vec2(beam, max(beam, cached.y)));
    }
    let extent = vec2(cloud.heights.y - point.y, point.y - cloud.heights.x);
    let reach = min(vec2(8400.0), extent / direction.y);
    let forward = cloud_bank_segment(point, direction, reach.x, footprint);
    let back = cloud_bank_segment(point, -direction, reach.y, footprint);
    let tail = cloud_sun_depths(world + direction * forward.x, world.y);
    // Distant banks attenuate the direct beam. Multiple scattering filling
    // this bank is governed by the depth through its own occupied segment.
    let beam_depth = mix(tail.z, tail.x + forward.y, resolve);
    let bank_depths = mix(tail.zy, vec2(forward.y, forward.y + back.y), resolve);
    return CloudBankSun(beam_depth, bank_depths);
}

fn cloud_local_sun(point:vec3<f32>,world:vec3<f32>,distance:f32,footprint:f32,sun_alignment:f32,placed:bool)->vec2<f32> {
    let samples = cloud.light_samples;
    if samples == 0u { return cloud_sun_depths(world,world.y).xy; }
    let path = mapping.path_border.xyz;
    // At high Sun the local interval is short. Its midpoint resolves the
    // current lobe, while the cumulative path supplies the remaining column.
    // Blend smoothly into full refinement as the Sun approaches grazing.
    let short_column = smoothstep(0.35,0.55,path.y)*select(1.0,0.0,placed);
    if short_column==1.0 {
        let reach=min(120.0,(cloud.heights.y-point.y)/path.y);
        let local=cloud_density(point+path*(0.5*reach),footprint)*reach;
        let handoff=world+path*reach;
        let depths=cloud_sun_depths(handoff,handoff.y);
        let toward_sun=local+depths.x;
        return vec2(toward_sun,max(toward_sun,depths.y));
    }
    // At very low Sun, cached height intervals can cover hundreds of
    // metres along the ray. A close silver lining reveals those intervals.
    // The coarse path cannot resolve the authored volume's internal lobes.
    // Use the same density at both ends of the grazing ray before handing it
    // back to the cached path as the Sun rises.
    let rim_detail=(1.0-smoothstep(0.10,0.17,path.y))*smoothstep(0.75,0.94,sun_alignment)
        *(1.0-smoothstep(10000.0,13500.0,distance));
    // Authored lobes can be narrower than a Sun-path column even at noon.
    // Resolve their column on the same density as the view ray, including
    // the unlit side. Blend back to the cached path beyond the placed range.
    let placed_detail=select(0.0,1.0-smoothstep(19000.0,32000.0,distance),placed);
    let direct_weight=max(rim_detail,placed_detail);
    var direct=vec2(0.0);
    if direct_weight>0.0 {
        let near_step=select(120.0, 66.0, placed)/f32(samples);
        let outside=cloud_march_sun_depth(point,path,(cloud.heights.y-point.y)/path.y,footprint,near_step);
        let inside=cloud_march_sun_depth(point,-path,(point.y-cloud.heights.x)/path.y,footprint,near_step);
        direct=vec2(outside,outside+inside);
        if direct_weight==1.0 {return direct;}
    }
    // A grazing ray can stay inside the same lobe for hundreds of metres.
    // Resolve that relief in the full density before asking the cached path
    // for everything beyond it. Keep the sample spacing when extending.
    let grazing = 1.0 - smoothstep(0.18, 0.35, path.y);
    let reach = min(mix(120.0, 720.0, grazing), (cloud.heights.y - point.y) / path.y);
    let step = min(reach, 120.0) / f32(samples);
    let tangent = vec3(path.z, 0.0, -path.x);
    let across = tangent * inverseSqrt(max(dot(tangent,tangent),1e-6));
    let up = cross(path, across);
    var local = 0.0;
    for (var j = 0u; j < samples * 6u; j++) {
        let start = f32(j) * step;
        let width = min(step, reach - start);
        if width <= 0.0 { break; }
        // Average across a grazing footprint with the existing taps.
        // Spread less along the ray so nearby gaps stay visible.
        let solar_footprint = max(footprint, 2.0 * width * grazing);
        let distance = start + 0.5 * width;
        let offset = SUN_FOOTPRINT[j % 6u];
        let along = select(-0.23,0.23,j % 2u == 0u);
        let spread = (across * offset.x + up * offset.y + path * along)
            * min(430.0, 175.0 + distance * 0.46) * grazing;
        local += cloud_density(point + path * distance + spread, solar_footprint) * width;
    }
    // In the distance the coarse path drives the complete diffuse column.
    // Replacing part of that column would expose the product's height nodes.
    let near = 1.0 - smoothstep(0.46, 0.59, distance / mapping.near.z);
    let refinement = grazing * near;
    let handoff = world + path * reach;
    let start_height = select(handoff.y,world.y,refinement > 0.0);
    let depths = cloud_sun_depths(handoff,start_height);
    let toward_sun = local + depths.x;
    // At low Sun the removed cached interval can span the whole lobe. Keep
    // the cached depth behind the sample and add it to the refined depth ahead.
    let below = max(0.0, depths.y - depths.z);
    var cached=vec2(toward_sun, mix(max(toward_sun, depths.y), toward_sun + below, refinement));
    if short_column>0.0 {
        let midpoint=cloud_density(point+path*(0.5*reach),footprint)*reach+depths.x;
        cached=mix(cached,vec2(midpoint,max(midpoint,depths.y)),short_column);
    }
    return mix(cached,direct,direct_weight);
}

fn cloud_bank_light(source:vec3<f32>,solar:vec3<f32>,point:vec3<f32>,sigma:f32,
                    distance:f32,footprint:f32,sun_depth:f32,sun_alignment:f32,bank:f32)->vec3<f32> {
    // A partly joined bank has side walls around each opening. Ahead of a
    // lit wall the density drops toward the Sun; inside a lobe it stays high.
    let ahead=cloud_density(point+mapping.path_border.xyz*max(170.0,2.0*footprint),footprint);
    let high_sun=smoothstep(0.32,0.66,mapping.path_border.y);
    // Small, thin gaps contribute less direct light when the Sun is high
    // and their walls no longer resolve within the distant pixel footprint.
    let distant=high_sun*smoothstep(4200.0,9500.0,distance);
    let relative=(sigma-ahead)/max(sigma,mix(0.08,0.32,distant)*cloud.physical.x);
    let exposed=smoothstep(-0.18,0.78,relative);
    let beam=exp(-mix(0.28,0.14,high_sun)*sun_depth);
    let interior=exp(-0.085*sun_depth);
    let billow=smoothstep(0.20,0.79,
        cloud_bank_billow(shape_noise,noise_sampler,cloud_shape_uv(point),footprint));
    let shade=(mix(0.29,0.19,high_sun)+0.36*interior+mix(0.38,0.29,high_sun)*exposed)
        *mix(0.61,1.18,billow);
    // At noon the Sun lights the inward wall of a gap from above. Keep
    // the wider transmission lobe on exposed walls, with a narrower falloff
    // into the bank so the same light does not wash out its whole underside.
    let edge_light=1.0-smoothstep(0.075,0.43,sigma/cloud.physical.x);
    let rim=beam*exposed*exposed*(0.095+0.21*high_sun*exposed*edge_light)*mix(1.0,0.48,distant);
    let glare=1.0-0.70*smoothstep(0.72,0.96,sun_alignment);
    return mix(source,source*shade*glare+solar*rim,bank);
}
