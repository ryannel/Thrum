fn water_optical_paths(
    row: SurfaceRow, world: vec3<f32>, pixel: vec2<u32>, n: vec3<f32>, v: vec3<f32>,
    covariance: vec3<f32>, sky: vec3<f32>, fresnel: f32, hollow_surface: bool, _body_slot: u32, _bent_n: vec3f,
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
        mirror_weight = 1.0;
        if hollow_surface { mirror_weight = mirror_band_weight(mirror, row.level); }
    }
    var reflected = empty_hit();
    var through = empty_hit();
    if BODY_OPTICS && (mask & GATHER_BODY_MASK) != 0u && (slope_weight > 0.0 || (mask & optics.shaft_extent.z) != 0u) {
        if mirror < 0 { reflected = trace_bodies(world, reflected_ray, reach, mask, 0.0); }
        through = trace_bodies(world, refracted_ray, optics.extinction_sight.w, mask, 0.0);
    }
    let depth = max(0.0, world.y - row.bed);
    let variance = max(0.0, covariance.x + covariance.z);
    let rough_limit = optics.downwelling_mirror.w;
    var still = 1.0 - smoothstep(rough_limit * 0.5, rough_limit, sqrt(variance));
    if hollow_surface {
        // A steep ripple can send the single scenery ray along the bed,
        // where it jumps between lit banks and empty depth. Fade the
        // uncertain scenery sample into the filtered environment there.
        still *= slope_weight * smoothstep(0.02, 0.22, reflected_ray.y);
    }
    var body = no_reflection(reach);
    if reflected.distance > 0.0 {
        let along = dot(reflected.point - world, reflected_ray);
        let slope = select(slope_weight, max(slope_weight, smoothstep(0.70, 0.98, n.y)),
            fall_coverage(reflected) > 0.018);
        let weight = reflected.edge * slope * reach_weight(along, reach);
        body = ReflectionLayer(reflected, along, weight);
    }
    var scene = no_reflection(reach);
    if mirror_weight < 1.0 && SCENE_REFLECTION && optics.reach_slope_scene.z != 0.0 && still > 0.0 && reflected_ray.y > 0.0 {
        scene = scene_reflection(world, reflected_ray, reach, still, body);
    }
    var outgoing: vec3<f32>;
    if body.along < scene.along {
        outgoing = reflect_layer(body, reflect_layer(scene, sky, fresnel), fresnel);
    } else {
        outgoing = reflect_layer(scene, reflect_layer(body, sky, fresnel), fresnel);
    }

    if BODY_OPTICS && mirror < 0 {
        outgoing = resolve_level_fall(outgoing, world, v, n, reach, mask, fresnel, reflected);
    }
    var mirror_coverage = 0.0;
    if mirror >= 0 {
        let light = mirror_light(mirror, world, n, covariance, depth, 0.25);
        let reflected_light = sky * (1.0 - light.a) + fresnel * light.rgb;
        outgoing = mix(outgoing, reflected_light, mirror_weight);
        mirror_coverage = light.a * mirror_weight;
    }

    var edge_depth = depth;
    let surface_distance = length(world - view.camera_xyz_time.xyz);
    var straight = empty_hit();
    if SEE_THROUGH_WATER && (mask & (GATHER_SHALLOW | GATHER_BODY_MASK)) != 0u {
        let sample = gather_at(optics_uv(pixel));
        // Registered objects contribute through their traced optical path.
        // The shallow scenery approximation must not pick them up again.
        if sample.distance > surface_distance && sample.point.y <= world.y + 0.005
            && !registered_source(sample) {
            straight = sample;
            edge_depth = min(edge_depth, max(0.0, world.y - sample.point.y));
        }
    }
    var thickness = depth / max(0.08, -refracted_ray.y);
    var descent = depth;
    var behind = vec3(0.0);
    var moved = empty_hit();
    if SEE_THROUGH_WATER && through.distance == 0.0 && (mask & GATHER_SHALLOW) != 0u
        && depth < optics.extinction_sight.w {
        if straight.distance > 0.0 {
            through = straight;
            let d = max(0.0, world.y - straight.point.y);
            // Distort the opaque lookup by the resolved slope and optical depth.
            // The unrefracted lookup remains the stable fallback at screen edges.
            let shift = n.xz * min(d, 4.0) * 0.35;
            let shifted = optics_project(straight.point + vec3(shift.x, 0.0, shift.y));
            let candidate = gather_at(shifted.xy);
            if candidate.distance > surface_distance && candidate.point.y <= world.y + 0.005
                && !registered_source(candidate) {
                moved = candidate;
            }
        }
    }
    if through.distance > 0.0 {
        thickness = length(through.point - world);
        let down = max(0.0, world.y - through.point.y);
        descent = down;
        edge_depth = min(edge_depth, down);
        behind = hit_light(through) * exp(-optics.downwelling_mirror.xyz * down);
        if moved.distance > 0.0 && any(moved.pixel != through.pixel) {
            let separation = abs(moved.point.y - through.point.y);
            let weight = moved.edge * (1.0 - smoothstep(0.02, 0.18, separation));
            let moved_down = max(0.0, world.y - moved.point.y);
            let moved_light = hit_light(moved) * exp(-optics.downwelling_mirror.xyz * moved_down);
            behind = mix(behind, moved_light, weight);
            thickness = mix(thickness, length(moved.point - world), weight);
            descent = mix(descent, moved_down, weight);
        }
    }
    let transmission = exp(-optics.extinction_sight.xyz * thickness);
    let downward = min(1.0, descent / max(thickness, 1e-6));
    let scatter = column_scatter(optics.extinction_sight.xyz, optics.downwelling_mirror.xyz,
        downward, transmission, exp(-optics.downwelling_mirror.xyz * descent));
    return OpticalPaths(outgoing, behind, transmission, scatter, edge_depth, mirror_coverage, mirror);
}
