
@compute @workgroup_size(8,8)
fn trace(@builtin(global_invocation_id) id:vec3<u32>) {
    let size=cloud.active_extent;
    let stride=cloud.temporal.z;
    let offset=vec2(cloud.temporal.y%stride,cloud.temporal.y/stride);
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
    let per_pixel = SURFACE_STOPS && !all_sky;
    let uv = select(cloud_texel_uv(texel), cloud_ground_texel_uv(texel), SURFACE_STOPS);
    let clip=cloud.inverse_raster*vec4(uv*vec2(2.0,-2.0)+vec2(-1.0,1.0),0.0,1.0);
    let camera=atmosphere.camera_altitude.xyz;let ray=normalize(clip.xyz/clip.w-camera);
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
        } else {
            for (var slot = 0u; slot < 4u; slot++) {
                let stop = select(distances[slot] * 0.001, 0.0, sky[slot]);
                textureStore(transport, vec2<i32>(texel), i32(slot), vec4(0.0, 0.0, 0.0, 1.0));
                textureStore(front, vec2<i32>(texel), i32(slot), vec4(0.0, 0.0, 0.0, stop));
            }
        }
        return;
    }
    let phase=cloud_phases(ray,atmosphere.sun_lux.xyz);
    let ground_sky = ground_sky_limit(ray, atmosphere.sun_lux.xyz);
    let light_angles=cloud_light_angles(-ray);
    let sun_alignment=dot(ray,mapping.path_border.xyz);
    // The sky behind the layer includes the high radiance of the solar disc.
    // Within its filtered footprint use the full transmission range of RGBA16F.
    let solar_margin = cloud.sun_angular_radius + 4.0 / f32(size.y);
    let covers_disc = dot(ray, atmosphere.sun_lux.xyz) >= cos(solar_margin);
    let transmission_floor = select(0.001, 1e-8, covers_disc);
    let sun_base=sun_irradiance(vec3(camera.x,cloud.heights.x,camera.z));
    let sun_top=sun_irradiance(vec3(camera.x,cloud.heights.y,camera.z));
    let bank=cloud_bank_weight(cloud.bank_noise.w);
    var distance=begin;var samples=0u;
    let sparse = weather_volume.far_index.x != 0u && (!SURFACE_STOPS || sparse_stops);
    var occupied_until = 0.0;
    for(var i=0u;i<cloud.sample_cap && distance<end && total.transmittance*part.transmittance>transmission_floor;i++) {
        let in_cloud=distance>=cloud_interval.x && distance<cloud_interval.y;
        let in_ground=distance>=fog_interval.x && distance<fog_interval.y;
        if !in_cloud && !in_ground {
            let next_cloud=select(end,cloud_interval.x,distance<cloud_interval.x && cloud_interval.x<cloud_interval.y);
            let next_ground=select(end,fog_interval.x,distance<fog_interval.x && fog_interval.x<fog_interval.y);
            distance=min(next_cloud,next_ground);
            continue;
        }
        if sparse && in_cloud && !in_ground && distance >= occupied_until {
            let span = cloud_ray_interval(air_camera + ray * distance, ray);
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
        let at=distance+step*0.5;
        let point=air_camera+ray*at;
        let world=camera+ray*at;
        let footprint=at/f32(size.y);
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
            let placed=cloud_placed(point,footprint);
            let material_footprint = select(footprint, max(footprint, 0.5 * step), WEATHER_SHARED_KEYS);
            var column=cloud_full_column(point, material_footprint);
            if column.x+placed.x>0.0 {
                let upper_sigma=column.x+placed.x;
                let detailed_sigma = upper_sigma * (far * detail);
                sigma += detailed_sigma;
                column.y += placed.y;
                column.z += placed.z;
                if upper_sigma>0.0 {
                    var solar=mix(sun_base,sun_top,clamp((point.y-cloud.heights.x)/(cloud.heights.y-cloud.heights.x),0.0,1.0));
                    var fog_depth = 0.0;
                    if per_pixel && !sparse_stops {
                        let ground = cloud_layer_ground_path(world);
                        solar *= ground.x;
                        fog_depth = ground.y;
                    }
                    let sunlit=any(solar>vec3(0.0));
                    var sun_depths=vec2(0.0);
                    var diffuse=vec3(0.0,0.0,1.0);
                    if sunlit {
                        if sparse && cloud.light_samples == 0u {
                            let bank_sun = cloud_bank_sun(point, world, material_footprint, at);
                            sun_depths = vec2(bank_sun.beam_depth, bank_sun.bank_depths.y);
                            diffuse = vec3(bank_sun.bank_depths, 1.0);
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
                    if WEATHER_SHARED_KEYS && placed.x == 0.0 && sunlit {
                        // The slanted Sun ray can escape beneath a crown even
                        // when the shoulder is sheltered from the rest of the
                        // upper hemisphere. Use actual keyed material above
                        // the sample to limit fill, leaving direct beam alone.
                        let daylight = smoothstep(0.28, 0.65, mapping.path_border.y);
                        let weight = daylight * (1.0 - smoothstep(14000.0, 24500.0, at));
                        if weight > 0.0 {
                            let above = cloud_coarse_column(point + vec3(0.0, 245.0, 0.0),
                                max(material_footprint, 95.0)).x;
                            let shelter = 1.0 - exp(-90.0 * above);
                            vertical.x += weight * 3.0 * shelter;
                            diffuse.z *= 1.0 - weight * (0.13 + 0.45 * shelter);
                        }
                    }
                    var source=cloud_source_with_diffuse(solar,phase,sun_depths.x,diffuse.xy,diffuse.z,
                        vertical,light_angles,at,transmission);
                    if bank>0.0 && placed.x==0.0 && sunlit {
                        source=cloud_bank_light(source,solar,point,upper_sigma,at,footprint,sun_depths.x,sun_alignment,bank);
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
            let air=environment_aerial(world,uv).transmission;
            // A part spans at most 0.25 of the lent air's optical depth.
            // Empty gaps require no composition; a distant occupied sample
            // starts a new part before it can be mixed with the nearer one.
            if part_mass>0.0 && any(-log(max(air,vec3(1e-20))/max(part_air,vec3(1e-20)))>=vec3(0.25)) {
                total=cloud_then(total,cloud_air_part(part,part_weighted,part_mass,camera,ray,uv));
                part=CloudTransport(vec3(0.0),1.0,0.0);part_weighted=0.0;part_mass=0.0;
            }
            if part_mass==0.0 {part_air=air;}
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
        distance+=step;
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
