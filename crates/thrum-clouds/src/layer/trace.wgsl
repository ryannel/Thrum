// Periodic 16x16 void-and-cluster rank tile, packed four pixels per word.
// The temporal rotation advances per submission, not per refresh phase.
const CLOUD_RAY_RANKS = array(
    0xe20033c0u, 0xa80e823au, 0x744e123eu, 0x8c69ea07u,
    0x8ea2da25u, 0x29d6b95fu, 0x37b091c5u, 0xaf4d7ea1u,
    0xb3467960u, 0x7c49ee26u, 0xcce568f7u, 0xf216dc1eu,
    0x11fac709u, 0x96049e70u, 0x86270c56u, 0x953fba5bu,
    0xbd358851u, 0xdbc253e4u, 0x489cbf34u, 0xd2a36cffu,
    0x671caae8u, 0x781b2e8au, 0xd171f0a9u, 0x20812f02u,
    0x47f17539u, 0x41fca5d5u, 0x8d2b155au, 0x63e3c3abu,
    0x97c90392u, 0xca7f5e0du, 0xec65e094u, 0xb8105942u,
    0x3655b1ddu, 0x0532e6bbu, 0x0ab74cadu, 0x4af4997bu,
    0x83f96b23u, 0xf59d6d24u, 0xd7852173u, 0x841ac82du,
    0xcd133da4u, 0x1750d9a7u, 0xef3bc1d3u, 0xcf5dac6au,
    0x5c8fe976u, 0x66934308u, 0x90579f2cu, 0x30fd4514u,
    0xdeae4fbcu, 0xe1b2f377u, 0xb401fb7du, 0x06987adfu,
    0x284018d4u, 0x0b3822beu, 0x316ecb4bu, 0x64e71dc6u,
    0x89eda080u, 0x8bd09b61u, 0x449a1fb6u, 0x3ca65887u,
    0xc46f54f8u, 0x7252fe19u, 0xf6d862ebu, 0x0fce2ab5u,
);

// How far off the air under an open sky's clouds is taken to be, in kilometres.
const BELOW_KM: f32 = 20.0;

fn cloud_ray_phase(texel: vec2<u32>, ordinal: u32) -> f32 {
    let pixel = (texel.y & 15u) * 16u + (texel.x & 15u);
    let rank = (CLOUD_RAY_RANKS[pixel / 4u] >> ((pixel & 3u) * 8u)) & 255u;
    return f32((rank + 149u * ordinal) & 255u) * (1.0 / 256.0) + (0.5 / 256.0);
}

// The ray of a texel's march and the stretches of it that hold cloud and ground condensate.
struct CloudSpan {
    uv: vec2<f32>,
    camera: vec3<f32>,
    ray: vec3<f32>,
    // The angle that a pixel covers.
    pixel_angle: f32,
    // What is behind the clouds under the horizon, and whether the march took a ray above it instead.
    below: CloudBelow,
    lifted: bool,
    banks: vec2<f32>,
    cloud: vec2<f32>,
    fog: vec2<f32>,
    ends: vec2<f32>,
    // How far the four pixels see, whether each sees sky, and the nearest of the distances.
    distances: vec4<f32>,
    sky: vec4<bool>,
    next_stop: f32,
    // False when the texel has been written, because its ray meets neither.
    marches: bool,
}

fn cloud_span(texel: vec2<u32>, depths: vec4<f32>, all_sky: bool) -> CloudSpan {
    let size=cloud.active_extent;
    let per_pixel = SURFACE_STOPS && !all_sky;
    let uv = select(cloud_texel_uv(texel), cloud_ground_texel_uv(texel), SURFACE_STOPS);
    let clip=cloud.inverse_raster*vec4(uv*vec2(2.0,-2.0)+vec2(-1.0,1.0),0.0,1.0);
    let camera=atmosphere.camera_altitude.xyz;let looks=normalize(clip.xyz/clip.w-camera);let ray=cloud_march_ray(looks,camera);
    // A sky pixel below the horizon shows land in clear daylight, which this sky does not give it.
    let below = cloud_below(select(ray, looks, cloud_sky_is_open()));
    let lifted = below.share > 0.0 && ray.y >= 0.0;
    var behind = cloud_below_seen(below);
    behind = vec4(behind.rgb * environment_storage_scale(), behind.a);
    // It is as far as the haze that hides it, so that it moves with a view that turns.
    let behind_front = select(vec2(0.0), vec2(BELOW_KM, 1.0 - behind.a), any(behind.rgb != vec3(0.0)));
    let uv_y = uv + vec2(0.0, 1.0 / f32(size.y));
    let clip_y = cloud.inverse_raster * vec4(uv_y * vec2(2.0, -2.0) + vec2(-1.0, 1.0), 0.0, 1.0);
    let ray_y = normalize(clip_y.xyz / clip_y.w - camera);
    let pixel_angle = max(length(ray_y - ray), 1.0 / f32(size.y));
    var begin=0.0;var end=cloud.heights.w;
    if abs(ray.y)>1e-7 {
        let a=(cloud.heights.x-camera.y)/ray.y;let b=(cloud.heights.y-camera.y)/ray.y;
        begin=max(0.0,min(a,b));end=min(end,max(a,b));
    }else if camera.y<cloud.heights.x || camera.y>cloud.heights.y {end=0.0;}
    // Out of the horizon's haze nothing is left to look for.
    if lifted && below.share >= 1.0 { end = 0.0; }
    if GROUND_STOPS {
        begin = max(begin, GROUND_RAMP_START_M);
    }
    let banks = cloud_far_banks(camera, ray);
    // Nothing shows behind the banks that close the view, and these are the longest rays.
    if banks.y > 0.9 { end = min(end, banks.x); }
    let cloud_interval=vec2(begin,end);
    let fog = ground_interval(camera,ray,cloud.heights.w);
    let fog_interval = vec2(max(fog.x, GROUND_RAMP_START_M), fog.y);
    if fog_interval.x<fog_interval.y {
        begin=select(fog_interval.x,min(begin,fog_interval.x),begin<end);
        end=max(end,fog_interval.y);
    }
    var distances = vec4(end);
    var sky = vec4(false);
    var next_stop = end;
    var span = CloudSpan(uv, camera, ray, pixel_angle, below, lifted, banks, cloud_interval,
                         fog_interval, vec2(begin, end), distances, sky, next_stop, true);
    if begin >= end && SURFACE_STOPS {
        if all_sky {
            textureStore(transport, vec2<i32>(texel), 0, behind);
            textureStore(front, vec2<i32>(texel), 0, vec4(behind_front, 0.0, -1.0));
        } else if all(depths > vec4(0.0)) {
            textureStore(front, vec2<i32>(texel), 0, vec4(-1.0, 0.0, 0.0, 0.0));
        } else {
            for (var slot = 0u; slot < 4u; slot++) {
                // The land's pixels too: a sky pixel beside them reads the first of the block's four.
                textureStore(transport, vec2<i32>(texel), i32(slot), behind);
                textureStore(front, vec2<i32>(texel), i32(slot), vec4(0.0, 0.0, 0.0, 0.0));
            }
        }
        span.marches = false;
        return span;
    }
    if per_pixel {
        for (var slot = 0u; slot < 4u; slot++) {
            let pixel = min(texel * 2u + cloud_stop_offset(slot), cloud.render_extent - 1u);
            let depth = depths[slot];
            sky[slot] = depth == 0.0;
            distances[slot] = cloud_stop_distance(pixel, camera, depth);
        }
        end = min(end, max(max(distances.x, distances.y), max(distances.z, distances.w)));
        next_stop = min(min(distances.x, distances.y), min(distances.z, distances.w));
    } else if !all_sky {
        let pixel = vec2<i32>(uv * vec2<f32>(cloud.render_extent));
        let depth = textureLoad(scene_depth, pixel, 0);
        if depth > 0.0 {
            let hit = cloud.inverse_raster * vec4(uv * vec2(2.0,-2.0)+vec2(-1.0,1.0),depth,1.0);
            end = min(end, length(hit.xyz / hit.w - camera));
        }
    }
    if begin >= end && SURFACE_STOPS {
        if all_sky {
            textureStore(transport, vec2<i32>(texel), 0, behind);
            textureStore(front, vec2<i32>(texel), 0, vec4(behind_front, 0.0, -1.0));
        } else if all(depths > vec4(0.0)) {
            textureStore(front, vec2<i32>(texel), 0, vec4(-1.0, 0.0, 0.0, 0.0));
        } else {
            for (var slot = 0u; slot < 4u; slot++) {
                let stop = select(distances[slot] * 0.001, 0.0, sky[slot]);
                textureStore(transport, vec2<i32>(texel), i32(slot), select(vec4(0.0, 0.0, 0.0, 1.0), behind, sky[slot]));
                textureStore(front, vec2<i32>(texel), i32(slot), vec4(0.0, 0.0, 0.0, stop));
            }
        }
        span.marches = false;
        return span;
    }
    span.ends = vec2(begin, end);
    span.distances = distances;
    span.sky = sky;
    span.next_stop = next_stop;
    return span;
}

// How many of its usual steps a ray takes at once, from what it still lets through and the optical
// depth of its last sample at the usual step. A dispatch waits for its longest rays, which are those
// through much thin cloud, and what lies behind the first tenth of the light is hardly seen.
fn cloud_step_share(seen: f32, depth: f32) -> f32 {
    let behind = 4.0 - 3.0 * smoothstep(0.004, 0.12, seen);
    // A ray that has just met a cloud takes its edge at the usual step, and a plume all of its
    // crumpled skin: there neighbouring rays part, and the picture shows it as contour lines.
    if WEATHER_SHARED_KEYS || depth == 0.0 { return behind; }
    return behind * clamp(0.15 / max(depth, 1e-4), 1.0, 2.5);
}

fn trace_texel(texel: vec2<u32>, depths: vec4<f32>, all_sky: bool) {
    let span = cloud_span(texel, depths, all_sky);
    if !span.marches { return; }
    let size = cloud.active_extent;
    let volume_flags = u32(cloud.volume.w);
    cloud_march_arm = volume_flags & 7u;
    cloud_billow_detail = WEATHER_SHARED_KEYS && (volume_flags & 8u) == 0u;
    let per_pixel = SURFACE_STOPS && !all_sky;
    let uv = span.uv;
    let camera = span.camera;
    let ray = span.ray;
    let air_camera = camera - vec3(cloud.drift.x, 0.0, cloud.drift.y);
    let pixel_angle = span.pixel_angle;
    let banks = span.banks;
    let cloud_interval = span.cloud;
    let fog_interval = span.fog;
    let begin = span.ends.x;
    var end = span.ends.y;
    let distances = span.distances;
    let sky = span.sky;
    var next_stop = span.next_stop;
    var total = CloudTransport(vec3(0.0), 1.0, 0.0);
    var part = CloudTransport(vec3(0.0), 1.0, 0.0);
    var part_weighted = 0.0;
    var part_mass = 0.0;
    var part_air = vec3(1.0);
    var weighted = 0.0;
    var opacity = 0.0;
    var stored = array<bool, 4>(false, false, false, false);
    var stops: array<CloudStop, 4>;
    cloud_ground = cloud_ground_share();
    cloud_deck_left = cloud_under_tower((camera + ray * cloud_interval.x).xz);
    let phase=cloud_phases(ray,atmosphere.sun_lux.xyz);
    let ground_sky = ground_sky_limit(ray, atmosphere.sun_lux.xyz);
    let light_angles=cloud_light_angles(-ray);
    let sun_alignment=dot(ray,mapping.path_border.xyz);
    let twilight = 1.0 - smoothstep(0.045, 0.22, atmosphere.sun_lux.y);
    // The sky behind the layer includes the high radiance of the solar disc.
    // Within its filtered footprint use the full transmission range of RGBA16F.
    let solar_margin = cloud.sun_angular_radius + 4.0 / f32(size.y);
    let covers_disc = dot(ray, atmosphere.sun_lux.xyz) >= cos(solar_margin);
    let transmission_floor = select(0.001, 1e-8, covers_disc);
    // How bright daylight makes the clouds. Low Sun keeps its own balance.
    let sunlight = select(mix(1.0, cloud.look.x, smoothstep(0.10, 0.45, atmosphere.sun_lux.y)),
        cloud.look.x, SHARED_LIGHT);
    let sun_base=sun_irradiance(vec3(camera.x,cloud.heights.x,camera.z));
    let sun_top=sun_irradiance(vec3(camera.x,cloud.heights.y,camera.z));
    let ground_plume_path = WEATHER_SHARED_KEYS && GROUND_STOPS
        && cloud.density_profile.y == 0.0
        && weather_volume.far_index.x != 0u
        && max(cloud.bank_noise.w, max(weather_volume.far_decks.x, weather_volume.far_decks.y)) == 0.0;
    let sparse = weather_volume.far_index.x != 0u && !GROUND_STOPS;
    // A program without choices has one way to light a sample: from the light cache.
    let valley_plume_path = !RUNTIME_CHOICES
        || (WEATHER_SHARED_KEYS && sparse && cloud.light_samples == 0u);
    let low_sun_env = select(0.0, 1.0 - smoothstep(0.36, 0.62, atmosphere.sun_lux.y), valley_plume_path);
    // Keep an incident horizon direction for the side of the plume at low Sun
    // and after the direct beam sets.
    let toward = mapping.path_border.xyz;
    let upper_direction = normalize(vec3(-toward.x, 1.65, -toward.z));
    var horizon_light = vec4(0.0);
    var high_sky_light = vec4(0.0);
    var ray_sky = vec4(0.0);
    if ground_plume_path && atmosphere.sun_lux.y < 0.02 {
        let horizon = ground_sky_limit(toward, atmosphere.sun_lux.xyz);
        let after_sunset = 1.0 - smoothstep(-0.015, 0.02, atmosphere.sun_lux.y);
        let afterglow = after_sunset * smoothstep(-0.085, -0.02, atmosphere.sun_lux.y);
        horizon_light = vec4(horizon.rgb, afterglow * horizon.w);
        high_sky_light = vec4(environment_sky_radiance(upper_direction), after_sunset);
    } else if low_sun_env > 0.0 {
        let afterglow = smoothstep(-0.11, -0.02, atmosphere.sun_lux.y);
        let horizon_dir = normalize(vec3(toward.x, 0.06, toward.z));
        horizon_light = vec4(environment_sky_radiance(horizon_dir), low_sun_env * afterglow);
        let twilight_cap = 1.0 - smoothstep(-0.01, 0.06, atmosphere.sun_lux.y);
        if twilight_cap > 0.0 {
            ray_sky = vec4(environment_sky_radiance(ray), twilight_cap);
        }
    }
    let bank=cloud_bank_weight(cloud.bank_noise.w);
    var distance=begin;var samples=0u;
    if cloud_march_removes(4u) { end = begin; }
    let daylight_available = select(0.0, smoothstep(0.38, 0.65, mapping.path_border.y),
        valley_plume_path);
    var occupied_until = 0.0;
    // Behind ground condensate no sparse levels say where the air is clear, so one sample of a wide
    // step asks. A placed cloud is not in that sample.
    let searches = GROUND_STOPS && cloud.density_profile.y == 0.0;
    var searched_until = 0.0;
    var held_sun = vec2(-1.0);
    // Bound the extra reads independently of the coarse traversal budget.
    // Once exhausted, complete the ray at its original rate.
    const extra_cap = 72u;
    var extra = 0u;
    var remaining = 0u;
    var fine_end = 0.0;
    var fine_width = 0.0;
    var previous_density = 0.0;
    let refine = WEATHER_SHARED_KEYS && sparse && cloud.density_profile.y == 0.0;
    // Where in its step a ray samples. The whole step hides every contour, and in a view that travels
    // it shows billows thinner than a step as a stipple. A third of it hides the contours too.
    let jitter = 0.5 + 0.35 * (cloud_ray_phase(texel, cloud.temporal.y) - 0.5);
    // A ray's step has doubled after this many samples.
    let lengthen = select(0.0, 1.0 / cloud.look.y, cloud.look.y > 0.0);
    for (var coarse = 0u; (coarse < cloud.sample_cap || remaining > 0u) &&
         distance < end && total.transmittance * part.transmittance > transmission_floor;) {
        if remaining == 0u { coarse += 1u; }
        let in_cloud=distance>=cloud_interval.x && distance<cloud_interval.y;
        let in_ground=distance>=fog_interval.x && distance<fog_interval.y;
        if !in_cloud && !in_ground {
            let next_cloud=select(end,cloud_interval.x,distance<cloud_interval.x && cloud_interval.x<cloud_interval.y);
            let next_ground=select(end,fog_interval.x,distance<fog_interval.x && fog_interval.x<fog_interval.y);
            distance=min(next_cloud,next_ground);
            continue;
        }
        if sparse && in_cloud && !in_ground && distance >= occupied_until {
            previous_density = 0.0;
            // The read's footprint grows with distance, at least the pixel's
            // and half the occupied step.
            let spread = max(pixel_angle, 0.0009);
            let span = cloud_view_interval(air_camera + ray * distance, ray, distance, spread);
            if span.x > 0.25 {
                distance = min(end, distance + span.x);
            }
            occupied_until = min(end, distance + span.y - span.x);
            if span.y == span.x || distance >= end { continue; }
        }
        samples+=1u;
        var step=min(end-distance,max(cloud.heights.z,distance*0.003));
        if sparse && occupied_until > distance {
            // Every ray of a dispatch waits for its longest, so the few that pass
            // many clouds set its time whatever the picture's size. The step can
            // lengthen with the samples a ray has spent, which are its far ones.
            let lengthened = 1.0 + f32(coarse) * lengthen;
            step = min(occupied_until - distance, min(step * lengthened,
                max(30.0, distance * 0.004) * lengthened));
        }
        if GROUND_STOPS && in_cloud {
            step = min(end - distance, step * cloud_step_share(
                total.transmittance * part.transmittance, previous_density * step));
        }
        if in_ground {
            // Increasing the upper plume stride must not change the
            // quadrature of the separately lent ground medium.
            if ground_plume_path {
                step = min(step, max(15.0, distance * 0.003));
            }
            step=min(step,min(fog_interval.y-distance,max(5.0,distance*0.012)));
        } else if distance<fog_interval.x && fog_interval.x<fog_interval.y {
            step=min(step,fog_interval.x-distance);
        }
        if (per_pixel || GROUND_STOPS) && cloud_interval.x < cloud_interval.y {
            if in_cloud {
                step = min(step, cloud_interval.y - distance);
            } else if distance < cloud_interval.x {
                step = min(step, cloud_interval.x - distance);
            }
        }
        if searches && in_cloud && !in_ground && previous_density == 0.0 && distance >= searched_until
            && ground_near_weight(distance) == 0.0 {
            var wide = min(3.0 * step, min(end, cloud_interval.y) - distance);
            if distance < fog_interval.x && fog_interval.x < fog_interval.y {
                wide = min(wide, fog_interval.x - distance);
            }
            let middle = distance + 0.5 * wide;
            let footprint = max(middle * pixel_angle, 0.5 * wide);
            if cloud_leaves_clear(air_camera + ray * middle, footprint) {
                distance += wide;
                continue;
            }
            searched_until = distance + wide;
        }
        let adaptive = refine && in_cloud && !in_ground && occupied_until > distance;
        var probe = vec4(0.0);
        var reuse_probe = false;
        if remaining == 0u && adaptive && extra + 2u <= extra_cap && step >= 30.0 {
            // Search with a single sample in empty support. Return to the
            // start of this unintegrated interval on entry or when a change
            // in optical thickness warrants finer sampling. In smooth
            // interiors reuse the probe, including its material footprint.
            let probe_at = distance + step * jitter;
            let footprint = max(probe_at * pixel_angle, 0.5 * step);
            if !cloud_march_removes(3u) {
                probe = cloud_full_column(air_camera + ray * probe_at, footprint);
            }
            reuse_probe = true;
            let enters = probe.x > 0.0 && previous_density == 0.0;
            let gradient = abs(probe.x - previous_density) * step;
            if enters || gradient > 0.045 {
                fine_end = distance + step;
                fine_width = step / 3.0;
                remaining = 3u;
                extra += 2u;
                reuse_probe = false;
            }
        }
        let fine = remaining > 0u;
        if fine {
            remaining -= 1u;
            step = select(fine_width, fine_end - distance, remaining == 0u);
        }
        let at = distance + step * select(0.5, jitter, adaptive);
        let point=air_camera+ray*at;
        let world=camera+ray*at;
        let footprint=at*pixel_angle;
        let transmission=total.transmittance*part.transmittance;
        var sigma=0.0;
        var radiance=vec3(0.0);
        let far = 1.0 - ground_near_weight(at);
        // Both integrators sample the coarse density through the handover.
        // The fine detail comes in with the boundary response beyond it.
        let detail = select(1.0, cloud_boundary_weight(at), GROUND_STOPS);
        if in_cloud && far > 0.0 && detail < 1.0 {
            let light = cloud_near_light(world, ray, atmosphere.sun_lux.xyz, at, transmission);
            let share = far * (1.0 - detail);
            sigma = light.extinction * share;
            radiance = (light.ambient + sun_irradiance(world) * light.surface_visibility * light.solar_kernel)
                * share;
        }
        if in_cloud && detail > 0.0 {
            var placed = vec4(0.0);
            if cloud.density_profile.y != 0.0 && !cloud_march_removes(3u) {
                placed = cloud_placed(point, footprint);
            }
            let material_footprint = select(footprint, max(footprint, 0.5 * step), WEATHER_SHARED_KEYS);
            var column = probe;
            if !reuse_probe && !cloud_march_removes(3u) {
                column = cloud_full_column(point, material_footprint);
            }
            previous_density = column.x;
            if column.x == 0.0 { held_sun = vec2(-1.0); }
            if column.x+placed.x>0.0 {
                let upper_sigma=column.x+placed.x;
                let detailed_sigma = upper_sigma * (far * detail);
                sigma += detailed_sigma;
                column.y += placed.y;
                column.z += placed.z;
                if upper_sigma > 0.0 && cloud_march_removes(1u) {
                    radiance += detailed_sigma * (0.02 * sun_base + 0.4 * cloud_ambient[0].rgb);
                } else if upper_sigma>0.0 {
                    let deck_fraction = cloud_deck_share(select(1.0, column.w / upper_sigma, WEATHER_SHARED_KEYS && sparse));
                    // With a shared light the deck's share has its own, and the rest is lit as heaps are.
                    let heaped = !SHARED_LIGHT || deck_fraction < 1.0;
                    let daylight = select(daylight_available
                            * (1.0 - select(smoothstep(0.15, 0.85, deck_fraction), 0.0, SHARED_LIGHT)),
                        0.0, placed.x > 0.0);
                    var solar=mix(sun_base,sun_top,clamp((point.y-cloud.heights.x)/(cloud.heights.y-cloud.heights.x),0.0,1.0));
                    var fog_depth = 0.0;
                    if GROUND_STOPS {
                        let ground = cloud_layer_ground_path(world);
                        solar *= ground.x;
                        fog_depth = ground.y;
                    }
                    let ground_plume = ground_plume_path && placed.x == 0.0;
                    let valley_plume = valley_plume_path && placed.x == 0.0;
                    let sunlit=heaped && any(solar>vec3(0.0));
                    // Keep the expensive lighting probes in the view-visible
                    // part of the bank. The shared cache still lights the
                    // small residual contribution deeper on that ray.
                    let refine_light = smoothstep(0.012, 0.08, transmission);
                    var sun_depths=vec2(0.0);
                    var diffuse=vec3(0.0,0.0,1.0);
                    // The valley's local light comes from the local light cache:
                    // one read at each cache level the sample blends. The tap
                    // path remains as the `cloud local light` knob's diagnostic.
                    let low_source = heaped && valley_plume && (daylight < 1.0 || !sunlit) && low_sun_env > 0.0;
                    let cached = LIGHT_CACHE_ENABLED && valley_plume && cloud_light_cache_selected();
                    var cache = cloud_light_cache_none();
                    if cached && ((sunlit && daylight < 1.0) || low_source || (daylight > 0.0 && sunlit)) {
                        cache = cloud_light_cache_read(point, at, deck_fraction);
                    }
                    // Where daylight and low Sun blend, the daylight light
                    // reuses the low-Sun path's Sun depth: one Sun-path read.
                    var shared_sun = -1.0;
                    if sunlit && daylight < 1.0 {
                        if cached {
                            sun_depths = cloud_valley_low_cached(world, point, cache, at, twilight, refine_light);
                            shared_sun = sun_depths.x;
                            diffuse = vec3(sun_depths, 1.0);
                        } else if valley_plume {
                            sun_depths = cloud_valley_low_sun(point, world, material_footprint, at, twilight, refine_light);
                            diffuse = vec3(sun_depths, 1.0);
                        } else if sparse && cloud.light_samples == 0u {
                            let bank_sun = cloud_bank_sun(point, world, material_footprint, at);
                            sun_depths = vec2(bank_sun.beam_depth, bank_sun.bank_depths.y);
                            diffuse = vec3(bank_sun.bank_depths, 1.0);
                        } else if ground_plume {
                            sun_depths = cloud_plume_sun(point, world, material_footprint, at, twilight, refine_light);
                            diffuse = vec3(sun_depths, 1.0);
                        } else {
                            // Behind mist a puff's own way to the Sun answers for two samples. Rays run in
                            // groups that wait for each other, so all of them ask at the same steps.
                            if !GROUND_STOPS || WEATHER_SHARED_KEYS || placed.x > 0.0 || held_sun.x < 0.0
                                || (samples & 1u) == 1u {
                                held_sun = cloud_local_sun(point, world, at, footprint, sun_alignment, placed.x > 0.0);
                            }
                            sun_depths = held_sun;
                            diffuse=vec3(sun_depths,1.0);
                            if placed.x>0.0 && cloud.light_samples>0u {
                                diffuse=cloud_placed_diffuse(point,world,footprint,sun_alignment,sun_depths,placed.x/upper_sigma);
                            }
                        }
                        if GROUND_STOPS {
                            sun_depths += vec2(fog_depth);
                            diffuse = vec3(diffuse.xy + vec2(fog_depth), diffuse.z);
                        }
                    }
                    var vertical = select(column.yz, max(column.yz, diffuse.xy * vec2(0.6, 0.35)), sparse);
                    var sky_depths = vec2(0.0);
                    var high_sky = 0.0;
                    var low_solar = solar;
                    if ground_plume {
                        sky_depths = cloud_plume_sky_depths(point, material_footprint, upper_sigma, twilight);
                        vertical = sky_depths * vec2(2.2, 1.0);
                        // Warm indirect light should not erase the difference
                        // between a transmitting rim and the recessed body.
                        let escape = exp(-mix(0.15, 0.35, twilight) * max(sky_depths.x, 0.25 * sun_depths.x));
                        diffuse.z *= mix(mix(0.42, 0.19, twilight), 1.0, escape);
                        // Warm direct scatter is strongest at thin exposed
                        // walls. Do not spread it across a thick shoulder
                        // merely because the far Sun cache remains open.
                        let shelter = 0.16 * sky_depths.x + 0.09 * sun_depths.x;
                        // Limit the unattenuated forward scatter at very
                        // thin, grazing walls. Background transmission
                        // still comes from the same material extinction.
                        let exposed_fringe = exp(-1.6 * sun_depths.x) * transmission;
                        low_solar *= mix(1.0, exp(-shelter) * (1.0 - 0.24 * exposed_fringe), twilight);
                    }
                    var source = vec3(0.0);
                    if low_source {
                        var low_light = CloudLowLight(0.0, vec3(0.0), 0.0);
                        if cached {
                            low_light = cloud_valley_low_cached_light(cache, at, transmission);
                        } else {
                            low_light = cloud_valley_low_taps(point, material_footprint, at, transmission, twilight);
                        }
                        source = cloud_heap_light(point, low_light, solar * sunlight, phase, upper_sigma,
                            sun_depths.x, sun_alignment, twilight, at, horizon_light, ray_sky);
                    } else if heaped && (daylight < 1.0 || !sunlit) {
                        source = cloud_source_with_diffuse(low_solar,phase,sun_depths.x,diffuse.xy,
                            diffuse.z,vertical,light_angles,at,transmission);
                        if ground_plume && twilight > 0.0 {
                            // Replace only the deck-model ambient. The direct Sun
                            // still uses the shared optical path and phase function.
                            if transmission > 0.012 {
                                high_sky = cloud_plume_high_sky(point, material_footprint, upper_sigma, upper_direction);
                            }
                            let ambient = cloud_plume_ambient(sky_depths, high_sky, horizon_light, high_sky_light);
                            source += twilight * (ambient - cloud_ambient_light(vertical));
                        }
                        if WEATHER_SHARED_KEYS && placed.x == 0.0 && sunlit {
                            let high_sun = smoothstep(0.28, 0.65, mapping.path_border.y);
                            let open = exp(-0.095 * sun_depths.x);
                            source *= mix(1.0, mix(0.70, 0.86, open), high_sun);
                        }
                        if bank > 0.0 && placed.x == 0.0 && sunlit {
                            source = cloud_bank_light(source,low_solar,point,upper_sigma,at,footprint,
                                sun_depths.x,sun_alignment,bank);
                        }
                    }
                    if daylight > 0.0 && sunlit {
                        var day_light = CloudDaylightLight(0.0, 0.0, vec3(0.0));
                        if cached {
                            day_light = cloud_daylight_cached(world, cache, at, transmission, shared_sun);
                        } else {
                            day_light = cloud_daylight_taps(point, world, material_footprint, at, transmission);
                        }
                        let heaped_source = cloud_heap_light(point,
                            CloudLowLight(day_light.local, day_light.probes, 0.0), solar * sunlight, phase,
                            upper_sigma, day_light.sun_depth + fog_depth, sun_alignment, twilight, at,
                            vec4(0.0), vec4(0.0));
                        source = mix(source, heaped_source, daylight);
                    }
                    if SHARED_LIGHT && deck_fraction > 0.0 {
                        source = mix(source, cloud_drawn_deck(sun_top, phase, column.yz, ray.y, transmission), deck_fraction);
                    }
                    radiance += detailed_sigma * source;
                }
            }
        }
        if in_ground {
            if far>0.0 {
                let fog=ground_light(world,ray,atmosphere.sun_lux.xyz,at,transmission,far<1.0,ground_sky);
                if fog.extinction>0.0 {
                    let solar=sun_irradiance(world)*fog.surface_visibility;
                    sigma+=fog.extinction*far;
                    radiance+=(fog.ambient+solar*ground_solar_kernel(fog, solar, ground_sky))*far;
                }
            }
        }
        if sigma>0.0 {
            let segment=cloud_beer(sigma,radiance,step);
            // A part spans at most 0.25 of the lent air's optical depth.
            let air = cloud_air(world, uv).transmission;
            // Empty gaps require no composition; a distant occupied sample
            // starts a new part before it can be mixed with the nearer one.
            if part_mass > 0.0 && any(-log(max(air, vec3(1e-20)) / max(part_air, vec3(1e-20))) >= vec3(0.25)) {
                total = cloud_then(total, cloud_air_part(part, part_weighted, part_mass, camera, ray, uv));
                part = CloudTransport(vec3(0.0), 1.0, 0.0);
                part_weighted = 0.0;
                part_mass = 0.0;
            }
            if part_mass == 0.0 { part_air = air; }
            if per_pixel && next_stop < distance + step {
                next_stop = cloud.heights.w;
                let state = CloudTracePart(total, part, weighted, opacity, part_weighted, part_mass);
                for (var slot = 0u; slot < 4u; slot++) {
                    if stored[slot] { continue; }
                    let stop = distances[slot];
                    if stop < distance + step {
                        stops[slot] = cloud_partial_stop(state, sigma, radiance, distance,
                            max(0.0, stop - distance), camera, ray, uv);
                        stored[slot] = true;
                    } else {
                        next_stop = min(next_stop, stop);
                    }
                }
            }
            let local_amount=part.transmittance*cloud_removed(segment.optical_depth);
            let amount=total.transmittance*local_amount;
            weighted+=amount*at;opacity+=amount;
            part_weighted+=local_amount*at;part_mass+=local_amount;
            part=cloud_then(part,segment);
        }
        distance = select(distance + step, fine_end, fine && remaining == 0u);
    }
    let front_distance = weighted / max(opacity, 1e-10);
    total = cloud_then(total, cloud_air_part(part, part_weighted, part_mass, camera, ray, uv));
    var beyond = CloudStop(total, front_distance, opacity);
    if banks.y > 0.0 {
        cloud_sample_billow = vec3(0.5);
        cloud_deck_left = cloud_under_tower((camera + ray * banks.x).xz);
        let source = cloud_drawn_deck(sun_top, phase, vec2(12.0), ray.y, 1.0);
        let bank = CloudTransport(source * banks.y, 1.0 - banks.y, -log(1.0 - banks.y));
        let amount = total.transmittance * banks.y;
        beyond.front = (weighted + amount * banks.x) / max(opacity + amount, 1e-10);
        beyond.opacity += amount;
        beyond.transport = cloud_then(total, cloud_air_part(bank, banks.x, 1.0, camera, ray, uv));
    }
    let ice = cloud_high_ice(camera, ray, pixel_angle);
    if ice.distance > 0.0 {
        let sheet = CloudTransport(ice.light, ice.transmittance, -log(ice.transmittance));
        beyond.transport = cloud_then(beyond.transport, cloud_air_part(sheet, ice.distance * (1.0 - ice.transmittance),
            1.0 - ice.transmittance, camera, ray, uv));
    }
    let below = span.below;
    if span.lifted {
        beyond.transport.scattering = mix(beyond.transport.scattering, below.light.rgb, below.share);
        beyond.transport.transmittance = mix(beyond.transport.transmittance, below.light.a, below.share);
    } else {
        let seen = cloud_below_seen(below);
        beyond.transport.scattering += beyond.transport.transmittance * seen.rgb;
        beyond.transport.transmittance *= seen.a;
    }
    if per_pixel {
        for (var slot = 0u; slot < 4u; slot++) {
            var stop = CloudStop(total, front_distance, opacity);
            if sky[slot] { stop = beyond; }
            if stored[slot] { stop = stops[slot]; }
            cloud_write_stop(vec2<i32>(texel), i32(slot), stop, samples, select(distances[slot] * 0.001, 0.0, sky[slot]));
        }
    } else {
        let value = vec4(beyond.transport.scattering * environment_storage_scale(), beyond.transport.transmittance);
        textureStore(transport, vec2<i32>(texel), 0, value);
        textureStore(front, vec2<i32>(texel), 0, vec4(beyond.front * 0.001, beyond.opacity, f32(samples), select(1.0, -1.0, all_sky)));
    }
}
