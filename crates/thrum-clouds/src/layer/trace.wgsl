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

fn cloud_ray_phase(texel: vec2<u32>, ordinal: u32) -> f32 {
    let pixel = (texel.y & 15u) * 16u + (texel.x & 15u);
    let rank = (CLOUD_RAY_RANKS[pixel / 4u] >> ((pixel & 3u) * 8u)) & 255u;
    return f32((rank + 149u * ordinal) & 255u) * (1.0 / 256.0) + (0.5 / 256.0);
}

@compute @workgroup_size(8,8)
fn trace(@builtin(global_invocation_id) id:vec3<u32>) {
    let size=cloud.active_extent;
    let stride=cloud.temporal.z;
    let phase_index = cloud.temporal.y % (stride * stride);
    let offset = vec2(phase_index % stride, phase_index / stride);
    // Dispatch just the current phase of a sparse trace. This visits the
    // same texels as a full dispatch with skipped lanes, without idle groups.
    let sparse_stops = cloud.sparse_stops != 0u;
    let texel=select(id.xy*stride+offset,id.xy,cloud.temporal.w!=0u || sparse_stops);
    if any(texel>=size) {return;}
    var depths = vec4(0.0);
    if sparse_stops {
        depths = cloud_block_depths(scene_depth, texel);
    }
    let all_sky = sparse_stops && all(depths == vec4(0.0));
    if all_sky && cloud.temporal.w == 0u && any(texel % stride != offset) { return; }
    trace_texel(texel, depths, all_sky, false);
}

@compute @workgroup_size(8,8)
fn trace_sky(@builtin(global_invocation_id) id:vec3<u32>, @builtin(workgroup_id) group:vec3<u32>,
             @builtin(num_workgroups) groups:vec3<u32>, @builtin(local_invocation_index) lane:u32) {
    let size=cloud.active_extent;
    let stride=cloud.temporal.z;
    let phase_index = cloud.temporal.y % (stride * stride);
    let offset = vec2(phase_index % stride, phase_index / stride);
    // The groups after the lattice trace the blocks whose retained stops the
    // surface pass rejected. In this dispatch their long rays overlap the sky's
    // instead of the frame waiting on them in a pass of their own.
    let lattice_rows = (size.y + 8u * stride - 1u) / (8u * stride);
    if group.y >= lattice_rows {
        let listed = cloud_land_listed(((group.y - lattice_rows) * groups.x + group.x) * 64u + lane);
        if listed.x != 0xffffffffu {
            trace_texel(listed, cloud_block_depths(scene_depth, listed), false, false);
        }
        return;
    }
    let texel = id.xy * stride + offset;
    if any(texel >= size) { return; }
    // Land and mixed blocks share the sky's rotating phase, in the same
    // compact dispatch, so no idle lane waits on a traced neighbour.
    let depths = cloud_block_depths(scene_depth, texel);
    let all_sky = all(depths == vec4(0.0));
    // The cost attribution's land-off arm (fourth camera word 2).
    if !all_sky && cloud.previous_camera.w == 2.0 { return; }
    trace_texel(texel, depths, all_sky, false);
}

@compute @workgroup_size(8,8)
fn trace_surface(@builtin(global_invocation_id) id:vec3<u32>) {
    let size=cloud.active_extent;
    if any(id.xy >= size) { return; }
    let depths = cloud_block_depths(scene_depth, id.xy);
    if all(depths == vec4(0.0)) { return; }
    // The phase dispatch traced this frame's lattice. Off its phase a block
    // with valid history keeps it; only a rejected block is traced out of turn.
    let stride = cloud.temporal.z;
    let phase_index = cloud.temporal.y % (stride * stride);
    let offset = vec2(phase_index % stride, phase_index / stride);
    if all(id.xy % stride == offset) { return; }
    trace_texel(id.xy, depths, false, true);
}

fn trace_texel(texel: vec2<u32>, depths: vec4<f32>, all_sky: bool, surface: bool) {
    let size=cloud.active_extent;
    cloud_march_arm = u32(cloud.volume.w);
    let sparse_stops = cloud.sparse_stops != 0u;
    let per_pixel = SURFACE_STOPS && !all_sky;
    let uv = select(cloud_texel_uv(texel), cloud_ground_texel_uv(texel), SURFACE_STOPS);
    let clip=cloud.inverse_raster*vec4(uv*vec2(2.0,-2.0)+vec2(-1.0,1.0),0.0,1.0);
    let camera=atmosphere.camera_altitude.xyz;let ray=normalize(clip.xyz/clip.w-camera);
    let uv_y = uv + vec2(0.0, 1.0 / f32(size.y));
    let clip_y = cloud.inverse_raster * vec4(uv_y * vec2(2.0, -2.0) + vec2(-1.0, 1.0), 0.0, 1.0);
    let ray_y = normalize(clip_y.xyz / clip_y.w - camera);
    let pixel_angle = max(length(ray_y - ray), 1.0 / f32(size.y));
    let air_camera=camera-vec3(cloud.drift.x,0.0,cloud.drift.y);
    var total=CloudTransport(vec3(0.0),1.0,0.0);
    var part=CloudTransport(vec3(0.0),1.0,0.0);
    var part_weighted=0.0;var part_mass=0.0;var part_air=vec3(1.0);
    var weighted=0.0;var opacity=0.0;
    var begin=0.0;var end=cloud.heights.w;
    if abs(ray.y)>1e-7 {
        let a=(cloud.heights.x-camera.y)/ray.y;let b=(cloud.heights.y-camera.y)/ray.y;
        begin=max(0.0,min(a,b));end=min(end,max(a,b));
    }else if camera.y<cloud.heights.x || camera.y>cloud.heights.y {end=0.0;}
    if SURFACE_STOPS && !sparse_stops {
        begin = max(begin, GROUND_RAMP_START_M);
    }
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
    var stored = array<bool, 4>(false, false, false, false);
    var stops: array<CloudStop, 4>;
    if begin >= end && sparse_stops {
        if all_sky {
            textureStore(transport, vec2<i32>(texel), 0, vec4(0.0, 0.0, 0.0, 1.0));
            textureStore(front, vec2<i32>(texel), 0, vec4(0.0, 0.0, 0.0, -1.0));
        } else if all(depths > vec4(0.0)) {
            textureStore(front, vec2<i32>(texel), 0, vec4(0.0));
        } else {
            for (var slot = 0u; slot < 4u; slot++) {
                textureStore(transport, vec2<i32>(texel), i32(slot), vec4(0.0, 0.0, 0.0, 1.0));
                textureStore(front, vec2<i32>(texel), i32(slot), vec4(0.0, 0.0, 0.0, 0.0));
            }
        }
        return;
    }
    if per_pixel {
        for (var slot = 0u; slot < 4u; slot++) {
            let pixel = min(texel * 2u + cloud_stop_offset(slot), cloud.render_extent - 1u);
            var depth = depths[slot];
            if !sparse_stops { depth = textureLoad(scene_depth, vec2<i32>(pixel), 0); }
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
    if begin >= end && sparse_stops {
        if all_sky {
            textureStore(transport, vec2<i32>(texel), 0, vec4(0.0, 0.0, 0.0, 1.0));
            textureStore(front, vec2<i32>(texel), 0, vec4(0.0, 0.0, 0.0, -1.0));
        } else if all(depths > vec4(0.0)) {
            textureStore(front, vec2<i32>(texel), 0, vec4(0.0));
        } else {
            for (var slot = 0u; slot < 4u; slot++) {
                let stop = select(distances[slot] * 0.001, 0.0, sky[slot]);
                textureStore(transport, vec2<i32>(texel), i32(slot), vec4(0.0, 0.0, 0.0, 1.0));
                textureStore(front, vec2<i32>(texel), i32(slot), vec4(0.0, 0.0, 0.0, stop));
            }
        }
        return;
    }
    // Off its phase a block keeps its history. A rejected block, or every block
    // when the history is invalid, joins the list the phase dispatch traces, so
    // its march neither holds a SIMD group of kept blocks nor runs alone.
    // The cost attribution's before-WP44 arm (fourth camera word 1) traces here.
    if surface && cloud.previous_camera.w != 1.0 {
        let keep = cloud.temporal.x != 0u && cloud.temporal.w == 0u && cloud.previous_camera.w == 0.0;
        if !keep || !cloud_land_carry(texel, depths, select(distances, vec4(0.0), sky), camera) {
            cloud_land_defer(texel);
        }
        return;
    }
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
    let sun_base=sun_irradiance(vec3(camera.x,cloud.heights.x,camera.z));
    let sun_top=sun_irradiance(vec3(camera.x,cloud.heights.y,camera.z));
    let ground_plume_path = WEATHER_SHARED_KEYS && per_pixel && !sparse_stops
        && cloud.density_profile.y == 0.0
        && weather_volume.far_index.x != 0u
        && max(cloud.bank_noise.w, max(weather_volume.far_decks.x, weather_volume.far_decks.y)) == 0.0;
    let sparse = weather_volume.far_index.x != 0u && (!SURFACE_STOPS || sparse_stops);
    let valley_plume_path = WEATHER_SHARED_KEYS && sparse && cloud.light_samples == 0u;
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
    // Bound the extra reads independently of the coarse traversal budget.
    // Once exhausted, complete the ray at its original rate.
    const extra_cap = 72u;
    var extra = 0u;
    var remaining = 0u;
    var fine_end = 0.0;
    var fine_width = 0.0;
    var previous_density = 0.0;
    let refine = WEATHER_SHARED_KEYS && sparse && cloud.density_profile.y == 0.0;
    let jitter = cloud_ray_phase(texel, cloud.temporal.y);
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
            step = min(occupied_until - distance, min(step, max(42.0, distance * 0.0018)));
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
        if per_pixel && cloud_interval.x < cloud_interval.y {
            if in_cloud {
                step = min(step, cloud_interval.y - distance);
            } else if distance < cloud_interval.x {
                step = min(step, cloud_interval.x - distance);
            }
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
        let detail = select(1.0, cloud_boundary_weight(at), per_pixel && !sparse_stops);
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
            if column.x+placed.x>0.0 {
                let upper_sigma=column.x+placed.x;
                let detailed_sigma = upper_sigma * (far * detail);
                sigma += detailed_sigma;
                column.y += placed.y;
                column.z += placed.z;
                if upper_sigma > 0.0 && cloud_march_removes(1u) {
                    radiance += detailed_sigma * (0.02 * sun_base + 0.4 * cloud_ambient[0].rgb);
                } else if upper_sigma>0.0 {
                    let deck_fraction = select(1.0, column.w / upper_sigma, WEATHER_SHARED_KEYS && sparse);
                    let daylight = select(daylight_available * (1.0 - smoothstep(0.15, 0.85, deck_fraction)),
                        0.0, placed.x > 0.0);
                    var solar=mix(sun_base,sun_top,clamp((point.y-cloud.heights.x)/(cloud.heights.y-cloud.heights.x),0.0,1.0));
                    var fog_depth = 0.0;
                    if per_pixel && !sparse_stops {
                        let ground = cloud_layer_ground_path(world);
                        solar *= ground.x;
                        fog_depth = ground.y;
                    }
                    let ground_plume = ground_plume_path && placed.x == 0.0;
                    let valley_plume = valley_plume_path && placed.x == 0.0;
                    let sunlit=any(solar>vec3(0.0));
                    // Keep the expensive lighting probes in the view-visible
                    // part of the bank. The shared cache still lights the
                    // small residual contribution deeper on that ray.
                    let refine_light = smoothstep(0.012, 0.08, transmission);
                    var sun_depths=vec2(0.0);
                    var diffuse=vec3(0.0,0.0,1.0);
                    // The valley's local light comes from the local light cache:
                    // one read at each cache level the sample blends. The tap
                    // path remains as the `cloud local light` knob's diagnostic.
                    let low_source = valley_plume && (daylight < 1.0 || !sunlit) && low_sun_env > 0.0;
                    let cached = valley_plume && cloud_light_cache_selected();
                    var cache = cloud_light_cache_none();
                    if cached && ((sunlit && daylight < 1.0) || low_source || (daylight > 0.0 && sunlit)) {
                        cache = cloud_light_cache_read(point, at);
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
                            sun_depths=cloud_local_sun(point,world,at,footprint,sun_alignment,placed.x>0.0);
                            diffuse=vec3(sun_depths,1.0);
                            if placed.x>0.0 && cloud.light_samples>0u {
                                diffuse=cloud_placed_diffuse(point,world,footprint,sun_alignment,sun_depths,placed.x/upper_sigma);
                            }
                        }
                        if per_pixel && !sparse_stops {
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
                        source = cloud_valley_low_source(
                            point, low_light, solar, phase,
                            upper_sigma, sun_depths.x, column.yz, sun_alignment, twilight, at,
                            horizon_light, ray_sky,
                        );
                    } else if daylight < 1.0 || !sunlit {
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
                            day_light = cloud_daylight_cached(world, cache, at, transmission, shared_sun, upper_sigma);
                        } else {
                            day_light = cloud_daylight_taps(point, world, material_footprint, at, transmission);
                        }
                        let heaped_source = cloud_daylight_source(day_light, solar, phase, upper_sigma, fog_depth);
                        source = mix(source, heaped_source, daylight);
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
            let air = environment_aerial(world, uv).transmission;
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
    if per_pixel {
        let final_stop = cloud_stop(CloudTracePart(total, part, weighted, opacity, part_weighted, part_mass),
                                    camera, ray, uv);
        for (var slot = 0u; slot < 4u; slot++) {
            var stop = final_stop;
            if stored[slot] { stop = stops[slot]; }
            cloud_write_stop(vec2<i32>(texel), i32(slot), stop, samples, select(distances[slot] * 0.001, 0.0, sky[slot]));
        }
    } else {
        let front_distance = weighted / max(opacity, 1e-10);
        total = cloud_then(total, cloud_air_part(part, part_weighted, part_mass, camera, ray, uv));
        let value = vec4(total.scattering * environment_storage_scale(), total.transmittance);
        textureStore(transport, vec2<i32>(texel), 0, value);
        textureStore(front, vec2<i32>(texel), 0, vec4(front_distance * 0.001, opacity, f32(samples), select(1.0, -1.0, all_sky)));
    }
}
