fn film_world(pixel: vec2<f32>, depth: f32) -> vec3<f32> {
    let uv = pixel * view_aux.viewport_inv_viewport.zw;
    let clip = vec4(uv * vec2(2.0, -2.0) + vec2(-1.0, 1.0), depth, 1.0);
    var homogeneous = view_aux.inverse_view_proj * clip;
    if HOLLOW_MIRROR_ENABLED {
        // The opaque depth was rasterized with this frame's jitter. Read
        // the same world location when sampling grout, normals and shadows.
        homogeneous = optics_unproject(uv, depth);
    }
    return homogeneous.xyz / max(homogeneous.w, 1e-9);
}

fn film_tangent(pixel: vec2<f32>, ground: vec3<f32>, offset: vec2<f32>) -> vec3<f32> {
    let nearby = pixel + offset;
    let depth = textureLoad(shore_depth, vec2<i32>(nearby), 0);
    let diff = film_world(nearby, depth) - ground;
    if depth < 1e-7 || length(diff) > 0.12 { return vec3(0.0); }
    return diff;
}

fn film_normal(pixel: vec2<f32>, ground: vec3<f32>) -> vec3<f32> {
    var tx = film_tangent(pixel, ground, vec2(1.0, 0.0));
    var ty = film_tangent(pixel, ground, vec2(0.0, 1.0));
    if HOLLOW_MIRROR_ENABLED {
        // A one-sided derivative makes the wet grout glint depend on which
        // side of the joint the reconstruction jitter samples.
        tx -= film_tangent(pixel, ground, vec2(-1.0, 0.0));
        ty -= film_tangent(pixel, ground, vec2(0.0, -1.0));
    }
    let plane = cross(tx, ty);
    if dot(plane, plane) < 1e-16 { return vec3(0.0, 1.0, 0.0); }
    return normalize(plane * select(-1.0, 1.0, plane.y >= 0.0));
}

fn film_footprint(ground: vec3<f32>, normal: vec3<f32>) -> f32 {
    let eye = view.camera_xyz_time.xyz - ground;
    let range = length(eye);
    let incidence = abs(dot(eye / max(range, 1e-4), normal));
    let support = select(1.0, 1.7, HOLLOW_MIRROR_ENABLED);
    return support * range * view_aux.viewport_inv_viewport.w / max(incidence, 0.08);
}

fn standing_film(pixel: vec2<f32>, ground: vec3<f32>, normal: vec3<f32>, wet: GroundWetness) -> Output {
    let appearance = wet_load(wet_class_start(wet.class_index) + 1u);
    let r = appearance.y;
    let v = normalize(view.camera_xyz_time.xyz - ground);
    let still = mix(vec3(0.0, 1.0, 0.0), normal, smoothstep(0.055, 0.24, length(normal.xz)));
    let footprint = distance(view.camera_xyz_time.xyz, ground) * view_aux.viewport_inv_viewport.w;
    let ripple = film_rings(ground, normal, footprint);
    let n = normalize(still - vec3(ripple.x, 0.0, ripple.y));
    let ray = reflect(-v, n);
    let facing = clamp(dot(v, n), 0.0, 1.0);
    let fresnel = water_fresnel(facing);
    let sky = environment_sky_radiance(ray);
    let reach = min(optics.reach_slope_scene.x, FILM_REFLECTION_REACH);
    // Reserve screen-space tracing for the grazing lobe, where its short
    // visible reach is enough to resolve a silhouette.
    let grazing = 1.0 - smoothstep(0.39, 0.76, facing);
    let sharpness = (1.0 - 0.85 * r) * smoothstep(0.005, 0.09, ray.y);
    let clarity = grazing * sharpness;
    let mirror = mirror_slot(ground.y, true);
    var mirror_weight = 0.0;
    if mirror >= 0 { mirror_weight = mirror_band_weight(mirror, ground.y); }
    var light = sky;
    if mirror_weight < 1.0 && clarity > 0.0 && optics.film_sources.z > 0u {
        let origin = ground + vec3(0.0, 0.009, 0.0);
        // The opaque bed is the film's own surface. Use the upward side
        // test to find scenery above it, including the wall and roof.
        let scenery = OpticsBody(vec4(0.0), vec4(0.0));
        let hit = trace(origin, ray, vec2(0.06, reach), scenery, false, vec2(0.0), 1.0);
        let along = dot(hit.point - origin, ray);
        let border = scene_edge(optics_uv(hit.pixel));
        let scene = ReflectionLayer(hit, along, clarity * hit.edge * border * reach_weight(along, reach));
        light = reflect_layer(scene, sky, 1.0);
    }
    var reactive = wet.cover * smoothstep(0.001, 0.014, length(ripple));
    if mirror >= 0 && sharpness > 0.0 {
        let rain_variance = dot(ripple, ripple);
        let covariance = vec3(0.5 * rain_variance, 0.0, 0.5 * rain_variance);
        // The rough paving film resolves a wider footprint than a still pool.
        let reflected = mirror_light(mirror, ground, n, covariance, 0.0, 0.9);
        // The secondary view still has scenery at non-grazing angles. Let
        // the film's Fresnel term control its strength as the view rises.
        let mirrored = sky * (1.0 - sharpness * reflected.a) + sharpness * reflected.rgb;
        light = mix(light, mirrored, mirror_weight);
        reactive = max(reactive, wet.cover * mirror_reactivity(
            mirror, pixel, ground.y, length(ripple), 0.0, 0.65 * sharpness * reflected.a));
    }
    let sun = environment_sun_direction();
    let half_ray = normalize(sun + v);
    let alignment = max(0.0, dot(n, half_ray));
    let a2 = max(0.0025, pow(r, 4.0));
    let distribution = a2 / (3.14159265 * pow(1.0 + alignment * alignment * (a2 - 1.0), 2.0));
    let incidence = max(0.0, dot(n, sun));
    let glint = min(3.0, distribution * incidence / max(0.06, 4.0 * facing));
    light += water_sun(ground) * (glint * point_sun_visibility(ground));
    let uv = pixel * view_aux.viewport_inv_viewport.zw;
    let air = environment_aerial(ground, uv);
    let colour = (light * air.transmission + air.scatter) * environment_storage_scale();
    return Output(vec4(colour, wet.cover * fresnel * 0.73), vec2(0.0), reactive);
}
