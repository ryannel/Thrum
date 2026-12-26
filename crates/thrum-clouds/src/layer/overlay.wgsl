@group(1) @binding(0) var overlay_output: texture_storage_2d_array<rgba16float,write>;
@group(1) @binding(1) var<uniform> overlay_rows: vec4<u32>;

@compute @workgroup_size(8, 4)
fn trace_overlay(@builtin(global_invocation_id) id: vec3<u32>) {
    let size = textureDimensions(overlay_output);
    if id.x >= size.x || id.y >= overlay_rows.y { return; }
    let pixel = vec2(id.x, id.y + overlay_rows.x);
    let ray = overlay_direction(id.z, (vec2<f32>(pixel) + 0.5) / vec2<f32>(size));
    let camera = atmosphere.camera_altitude.xyz;
    let start = camera - vec3(cloud.drift.x, 0.0, cloud.drift.y);
    var begin = 0.0;
    var end = cloud.heights.w;
    if abs(ray.y) > 1e-7 {
        let a = (cloud.heights.x - start.y) / ray.y;
        let b = (cloud.heights.y - start.y) / ray.y;
        begin = max(0.0, min(a, b));
        end = min(end, max(a, b));
    } else if start.y < cloud.heights.x || start.y > cloud.heights.y {
        end = 0.0;
    }
    let cloud_interval = vec2(begin, end);
    let fog_interval = ground_interval(camera, ray, cloud.heights.w);
    if fog_interval.x < fog_interval.y {
        begin = select(fog_interval.x, min(begin, fog_interval.x), begin < end);
        end = max(end, fog_interval.y);
    }
    var scattering = vec3(0.0);
    var transmission = 1.0;
    cloud_ground = cloud_ground_share();
    cloud_deck_left = cloud_under_tower((camera + ray * cloud_interval.x).xz);
    if end > begin {
        let base_sun = sun_irradiance(vec3(camera.x, cloud.heights.x, camera.z));
        let top_sun = sun_irradiance(vec3(camera.x, cloud.heights.y, camera.z));
        let phases = cloud_phases(ray, atmosphere.sun_lux.xyz);
        let ground_sky = ground_sky_limit(ray, atmosphere.sun_lux.xyz);
        let angles = cloud_light_angles(-ray);
        var distance = begin;
        var occupied_until = 0.0;
        for (var i = 0u; i < 192u && distance < end && transmission > 0.0001; i++) {
            let in_cloud = distance >= cloud_interval.x && distance < cloud_interval.y;
            let in_fog = distance >= fog_interval.x && distance < fog_interval.y;
            if !in_cloud && !in_fog {
                let next_cloud = select(end, cloud_interval.x, distance < cloud_interval.x && cloud_interval.x < cloud_interval.y);
                let next_fog = select(end, fog_interval.x, distance < fog_interval.x && fog_interval.x < fog_interval.y);
                distance = min(next_cloud, next_fog);
                continue;
            }
            if in_cloud && !in_fog && cloud.ground_stops == 0u && weather_volume.far_index.x != 0u && distance >= occupied_until {
                let span = cloud_ray_interval(start + ray * distance, ray);
                if span.x > 0.25 { distance = min(end, distance + span.x); }
                occupied_until = min(end, distance + span.y - span.x);
                if span.y == span.x || distance >= end { continue; }
            }
            var step = min(end - distance, max(32.0, distance * 0.022));
            if occupied_until > distance { step = min(step, occupied_until - distance); }
            if in_fog {
                step = min(step, min(fog_interval.y - distance, max(2.0, distance * 0.05)));
            } else if distance < fog_interval.x && fog_interval.x < fog_interval.y {
                step = min(step, fog_interval.x - distance);
            }
            let at = distance + 0.5 * step;
            let point = start + ray * at;
            let world = camera + ray * at;
            var sigma = 0.0;
            var source = vec3(0.0);
            if in_cloud {
                let footprint = max(step * 0.5, at / f32(size.y));
                let column = cloud_coarse_column(point, footprint);
                let placed = cloud_placed(point, footprint);
                let upper_sigma = column.x + placed.x;
                if upper_sigma > 0.0 {
                    let depths = cloud_sun_depths(world, point.y);
                    let vertical = max(column.yz, select(vec2(0.0), depths.xy * vec2(0.6, 0.35), weather_volume.far_index.x != 0u)) + placed.yz;
                    let solar = mix(base_sun, top_sun, clamp((point.y - cloud.heights.x) /
                        (cloud.heights.y - cloud.heights.x), 0.0, 1.0));
                    let ground = cloud_layer_ground_path(world);
                    if SHARED_LIGHT {
                        let deck = cloud_deck_share(column.w / upper_sigma);
                        if deck < 1.0 {
                            source = cloud_heap_source(point, world, solar, phases, upper_sigma, ray, at);
                        }
                        if deck > 0.0 {
                            source = mix(source, cloud_deck_source(top_sun, phases,
                                cloud_deck_depths(column.yz, ray.y, transmission), cloud_ground, ray.y)
                                * cloud_deck_left, deck);
                        }
                    } else {
                        source = cloud_source(solar * ground.x, phases, depths.xy + vec2(ground.y),
                            vertical, angles, at, transmission);
                    }
                    sigma = upper_sigma;
                }
            }
            if in_fog {
                let fog = ground_light(world, ray, atmosphere.sun_lux.xyz, at, transmission, at <= CLOUD_RAMP_END_M, ground_sky);
                if fog.extinction > 0.0 {
                    let solar = sun_irradiance(world) * fog.surface_visibility;
                    source = (sigma * source + fog.ambient
                        + solar * ground_solar_kernel(fog, solar, ground_sky)) / (sigma + fog.extinction);
                    sigma += fog.extinction;
                }
            }
            if sigma > 0.0 {
                let depth = sigma * step;
                scattering += transmission * cloud_removed(depth) * source;
                transmission *= exp(-depth);
            }
            distance += step;
        }
    }
    let ice = cloud_high_ice(camera, ray, 1.0 / f32(size.y));
    scattering += transmission * ice.light;
    transmission *= ice.transmittance;
    // Below the horizon the chart is ground in clear daylight, which this sky does not give it.
    let below = cloud_below_seen(cloud_below(ray));
    scattering += transmission * below.rgb;
    transmission *= below.a;
    textureStore(overlay_output, vec2<i32>(pixel), i32(id.z), vec4(scattering, transmission));
}
