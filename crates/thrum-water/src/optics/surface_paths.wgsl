fn water_optical_paths(
    row: SurfaceRow, world: vec3<f32>, pixel: vec2<u32>, n: vec3<f32>, v: vec3<f32>,
    covariance: vec3<f32>, sky: vec3<f32>, fresnel: f32, hollow_surface: bool, body_slot: u32, bent_n:vec3f,
) -> OpticalPaths {
    let mask = optics_mask(pixel);
    let reach = optics.reach_slope_scene.x;
    let slope_limit = optics.reach_slope_scene.y;
    let slope_weight = smoothstep(slope_limit, mix(slope_limit, 1.0, 0.44), n.y);
    let reflected_ray = reflect(-v, n);
    let refracted_ray = refract(-v, n, 1.0 / 1.333);
    let mirror = mirror_slot(row.level, hollow_surface);
    var mirror_weight = 0.0;
    if mirror >= 0 {
        mirror_weight = mirror_surface_weight(mirror, row.level, hollow_surface);
        if PLUNGING_SURF {
            // A level reflection plane has no valid projection on a hanging lip.
            mirror_weight *= smoothstep(0.52, 0.94, n.y) * smoothstep(0.0, 0.10, reflected_ray.y);
        }
    }
    let depth = max(0.0, world.y - row.bed);
    let variance = max(0.0, covariance.x + covariance.z);
    let rough_limit = optics.downwelling_mirror.w;
    var still = 1.0 - smoothstep(rough_limit * 0.5, rough_limit, sqrt(variance));
    // Only rough water drops local scene reflection above the grade; calm water
    // keeps its full-coverage planar mirror intact through the mouth and sea.
    let mouth_rough = 1.0 - still;
    let mouth = select(
        0.0,
        mouth_reflection_weight(body_slot, world.xz) * mouth_rough,
        !hollow_surface && mirror >= 0 && mouth_rough > 0.0 && depth > 0.04,
    );
    // With no mirror view drawn where the scene asks for one, the screen
    // trace stands in for it. Like the mirror lookup, it keeps reflecting
    // rippled water: its ray relaxes toward the level reflection as the
    // footprint spans many wave normals, instead of fading at the cutoff.
    var scene_ray = reflected_ray;
    if optics.trace_budget.z != 0u && !hollow_surface {
        let rms = sqrt(variance);
        let ripple = smoothstep(0.001, 0.035, max(rms, length(n.xz)));
        let broad = smoothstep(0.045, 0.18, rms * ripple);
        let relaxed = normalize(mix(vec3(0.0, 1.0, 0.0), n, ripple * (1.0 - 0.92 * broad)));
        scene_ray = reflect(-v, relaxed);
        still = 1.0;
    }
    let needs_local = mirror_weight < 1.0 || mouth > 0.0;
    var reflected = empty_hit();
    var through = empty_hit();
    if BODY_OPTICS && (mask & GATHER_BODY_MASK) != 0u && slope_weight > 0.0 {
        if needs_local { reflected = trace_bodies(world, reflected_ray, reach, mask, 0.0); }
        through = trace_bodies(world, refracted_ray, optics.extinction_sight.w, mask, 0.0);
    }
    if PLUNGING_SURF && !hollow_surface { still *= smoothstep(0.25,0.91,n.y); }
    if hollow_surface {
        // A steep ripple can send the single scenery ray along the bed,
        // where it jumps between lit banks and empty depth. Fade the
        // uncertain scenery sample into the filtered environment there.
        still *= slope_weight * smoothstep(0.02, 0.22, reflected_ray.y);
    }
    var body = no_reflection(reach);
    if reflected.distance > 0.0 {
        let along = dot(reflected.point - world, reflected_ray);
        let weight = reflected.edge * slope_weight * reach_weight(along, reach);
        body = ReflectionLayer(reflected, along, weight);
    }
    var scene = no_reflection(reach);
    if needs_local && SCENE_REFLECTION && optics.reach_slope_scene.z != 0.0 && still > 0.0 && scene_ray.y > 0.0 {
        scene = scene_reflection(world, scene_ray, reach, still, body);
    }
    var outgoing: vec3<f32>;
    if body.along < scene.along {
        outgoing = reflect_layer(body, reflect_layer(scene, sky, fresnel), fresnel);
    } else {
        outgoing = reflect_layer(scene, reflect_layer(body, sky, fresnel), fresnel);
    }

    var mirror_coverage = 0.0;
    if mirror >= 0 {
        let light = mirror_light(mirror, world, n, covariance, depth, 0.25);
        var reflected_light = sky * (1.0 - light.a) + fresnel * light.rgb;
        if mouth > 0.0 && light.a > 0.0 {
            let luma = vec3(0.2126, 0.7152, 0.0722);
            let local_luma = dot(outgoing, luma);
            let deficit = max(0.0, local_luma - dot(reflected_light, luma));
            if deficit > 0.0 {
                // Keep local reflected light where the flat receiver plane
                // overstates the graded surface's loss of sky. Add its actual
                // colour, not neutral glare. Fade out at the thin sheet
                // edge so this does not brighten the separate shore film.
                let interior = smoothstep(0.04, 0.24, depth);
                let share = mouth * interior * 0.94 * deficit / max(local_luma, 0.00001);
                reflected_light += outgoing * share;
            }
        }
        outgoing = mix(outgoing, reflected_light, mirror_weight);
        mirror_coverage = light.a * mirror_weight;
    }

    var edge_depth = depth;
    let surface_distance = length(world - view.camera_xyz_time.xyz);
    var straight = empty_hit();
    if SEE_THROUGH_WATER && (mask & (GATHER_SHALLOW | GATHER_BODY_MASK)) != 0u {
        let sample = gather_at(optics_uv(pixel));
        // Contact is measured on the incident pixel, including a hull.
        // A thin film can end before the first refracted trace interval.
        // Treating that miss as deep water paints an opaque border round
        // a wet deck. Only the traced path carries registered body colour.
        if sample.distance > 0.0 && sample.point.y <= world.y + 0.005 {
            let path = sample.distance - surface_distance;
            if path >= -0.0001 {
                edge_depth = min(edge_depth, max(0.0, path));
                if path > 0.0 && !registered_source(sample) { straight = sample; }
            }
        }
    }
    let column_length = depth / max(0.08, -refracted_ray.y);
    var thickness = column_length;
    var descent = depth;
    var behind = vec3(0.0);
    var moved = empty_hit();
    let body_hit = through.distance > 0.0;
    if SEE_THROUGH_WATER && !body_hit && (mask & GATHER_SHALLOW) != 0u
        && depth < optics.extinction_sight.w {
        if straight.distance > 0.0 {
            through=straight;
            // Keep the gathered perspective as the reference for a plane.
            // Move the lookup by the change of the intersection of two
            // Snell rays with the local bottom. A normal tilted to +X
            // bends light travelling into the water toward -X.
            let flat = refract(-v, vec3(0.,1.,0.), 1.0/1.333);
            let d=max(0.0,world.y-straight.point.y);
            let bent_ray=refract(-v,bent_n,1.0/1.333);
            let down=-bent_ray.y;
            let bent=bent_ray.xz/max(0.1,down);
            let delta=bent-flat.xz/max(0.1,-flat.y);
            let shift=d*delta*smoothstep(0.12,0.54,down);
            let uv=optics_project(straight.point + vec3(shift.x,0.,shift.y)).xy;
            let candidate=gather_at(uv);
            if candidate.distance>surface_distance && candidate.point.y<=world.y+0.005 &&
                !registered_source(candidate) {
                moved=candidate;
                // The displacement at the bottom may land on the side
                // of a post much nearer the surface. Project the same
                // ray to that depth before taking anything from the post.
                let y=world.y-candidate.point.y;
                let gap=abs(d-y);
                if optics.trace_budget.y!=1u {
                    moved.edge*=1.-smoothstep(0.02,0.18,gap);
                } else if gap>0.02 && d>0.001 && v.y>0.01 && y>0.0 {
                    let end=straight.point+vec3(shift.x,0.,shift.y);
                    let retry=gather_at(optics_project(world+(end-world)*(y/d)).xy);
                    if retry.distance>surface_distance && retry.point.y<=world.y+0.005
                        && !registered_source(retry) {
                        let error=abs(retry.point.y-candidate.point.y);
                        let support=1.-smoothstep(0.25,0.75,error/gap);
                        if y<d {
                            moved.edge*=support;
                        } else {
                            moved=retry;
                            moved.edge*=support;
                        }
                    } else { moved.edge=0.; }
                }
            }
        }
    }
    var bed_support = 1.0;
    if through.distance > 0.0 {
        thickness = length(through.point - world);
        let down = max(0.0, world.y - through.point.y);
        descent = down;
        if body_hit { edge_depth = min(edge_depth, down); }
        behind = hit_light(through) * exp(-optics.downwelling_mirror.xyz * down);
        if moved.distance > 0.0 && any(moved.pixel != through.pixel) {
            let weight=moved.edge;
            let moved_down = max(0.0, world.y - moved.point.y);
            let moved_light = hit_light(moved) * exp(-optics.downwelling_mirror.xyz * moved_down);
            behind = mix(behind, moved_light, weight);
            thickness = mix(thickness, length(moved.point - world), weight);
            descent = mix(descent, moved_down, weight);
        }
        if !body_hit && !hollow_surface {
            // Across a wave the incident pixel can see through a crest
            // to dry ground. Ease out the bed and its optical path together
            // as that ray goes level, ending at the gather's 5 mm limit.
            // Both hits are on the incident ray. Subtracting separately
            // unprojected heights loses the drop in a distant, narrow view.
            let run = max(0.0, straight.distance - surface_distance);
            bed_support = smoothstep(-0.005, 0.08 * run, v.y * run);
            if !PLUNGING_SURF {
                behind *= bed_support;
                thickness = mix(column_length, thickness, bed_support);
                descent = mix(depth, descent, bed_support);
            }
        }
    }
    var transmission = exp(-optics.extinction_sight.xyz * thickness);
    let c = optics.extinction_sight.xyz;
    let k = optics.downwelling_mirror.xyz;
    let slope = min(1.0, descent / max(thickness, 1e-6));
    var scatter = column_scatter(c, k, slope, transmission, exp(-k * descent));
    if PLUNGING_SURF && !body_hit {
        // The shallow gather represents the bed along the incident view.
        // On a steep face the transmitted ray can run horizontally through
        // the crest, or return to air. A missing or unrelated bed sample
        // cannot attenuate the deep-water in-scatter as a near black object.
        let downward = smoothstep(0.03,0.50,-refracted_ray.y);
        // The incident sample is at this raster pixel, including the
        // first and last rows. Only the displaced lookup can leave the
        // image. Its border weight has already returned to this sample.
        // A distant opaque hit disappears at the incident horizon.
        // Give that part of the footprint the same deep column along
        // the refracted ray on both sides of the horizon.
        let sight = optics.extinction_sight.w;
        let near = 1.0 - smoothstep(0.5 * sight, sight, thickness);
        let footprint = smoothstep(0.12,0.82,n.y) * downward * near * bed_support * f32(through.distance>0.0);
        let deep = column_scatter(c, k, max(0.08,-refracted_ray.y), vec3(0.), vec3(0.));
        transmission *= footprint;
        scatter = mix(deep, scatter, footprint);
    }
    return OpticalPaths(outgoing, behind, transmission, scatter, edge_depth, mirror_coverage, mirror);
}
