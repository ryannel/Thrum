const WATER_INDEX = 1.333;

fn lens_point(uv: vec2<f32>) -> vec3<f32> {
    let p = optics_unproject(uv, 1.0);
    return p.xyz / p.w;
}

struct LensPoint {
    point: vec3<f32>,
    surface: f32,
    signed_depth: f32,
}

fn trace_lens(uv: vec2<f32>) -> LensPoint {
    let point = lens_point(uv);
    let boundary = lens_boundary(point);
    // The sea cannot immerse a camera in an open, dry compartment.
    // Use the same oriented volume as the surface ownership test.
    if boundary <= reflection_bed(point.xz) || inside_hull(point) {
        return LensPoint(point, point.y - 1.0, -1.0);
    }
    return LensPoint(point, boundary, boundary - point.y);
}

// Evaluate the integral in a bounded form at either endpoint. Near c == K*m,
// use the series so the removable singularity does not lose precision.
fn water_path_integral(length_m: f32, start_depth: f32, end_depth: f32) -> vec3<f32> {
    let c = optics.extinction_sight.xyz;
    let k = optics.downwelling_mirror.xyz;
    let first = k * start_depth;
    let last = c * length_m + k * end_depth;
    let delta = abs(last - first);
    let small = 1.0 - 0.5 * delta + delta * delta / 6.0;
    let exact = (1.0 - exp(-delta)) / max(delta, vec3(0.00001));
    return length_m * exp(-min(first, last)) * select(exact, small, delta < vec3(0.01));
}

fn under_sun(point: vec3<f32>) -> vec3<f32> {
    return water_sun(point) * max(0.0, environment_sun_direction().y);
}

fn under_incident(point: vec3<f32>) -> vec3<f32> {
    return environment_diffuse(vec3(0.0, 1.0, 0.0)) + under_sun(point);
}

fn water_path(
    light: vec3<f32>, incident: vec3<f32>, length_m: f32, start_depth: f32, end_depth: f32,
) -> vec3<f32> {
    let c = optics.extinction_sight.xyz;
    let scatter = incident * water.scatter.rgb * c / 3.14159265;
    return light * exp(-c * length_m)
        + scatter * water_path_integral(length_m, start_depth, end_depth);
}

fn combine_underwater_light(
    path_light: vec3<f32>, shaft_light: vec3<f32>, sun_point: vec3<f32>,
    length_m: f32, start_depth: f32, end_depth: f32,
) -> vec3<f32> {
    if all(shaft_light >= vec3(0.0)) { return path_light + shaft_light; }
    // The reduced-resolution march can span farther than this pixel at a
    // silhouette. Its signed correction can remove only this path's Sun.
    let scatter = under_sun(sun_point) * water.scatter.rgb * optics.extinction_sight.xyz / 3.14159265;
    let sun_path = scatter * water_path_integral(length_m, start_depth, end_depth);
    return path_light + max(shaft_light, -sun_path);
}

// The derivative measures the height change per pixel across the line.
// Keep the dry side intact and grade the first covered pixel of the lens.
fn lens_coverage(depth: f32, pixel_height: f32) -> f32 {
    return smoothstep(0.0, max(pixel_height, 0.00001), depth);
}

fn lens_grazing_light(ray: vec3<f32>) -> vec3<f32> {
    return environment_sky_radiance(normalize(vec3(ray.x, 0.025, ray.z)));
}

@vertex fn underwater_vertex(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
    let p = vec2<f32>(vec2(i & 1u, i >> 1u)) * 4.0 - 1.0;
    return vec4(p, 0.0, 1.0);
}

// Do not test the medium-history pass here. A newly dry pixel
// may have been wet last frame and still needs history rejection.
@vertex fn lens_image_vertex(@builtin(vertex_index) i: u32, @location(0) cut: vec2<u32>) -> @builtin(position) vec4<f32> {
    if USE_LENS_CEILING && cut.y == 0u && cut.x <= FACE_LIMIT {
        return vec4(0.0, 0.0, 0.0, 1.0);
    }
    let p = vec2<f32>(vec2(i & 1u, i >> 1u)) * 4.0 - 1.0;
    return vec4(p, 0.0, 1.0);
}

fn water_to_gather(eye: LensPoint, uv: vec2<f32>) -> vec3<f32> {
    let hit = gather_at(uv);
    let camera = view.camera_xyz_time.xyz;
    let reach = min(optics.extinction_sight.w * 4.0, 4000.0);
    let ray = normalize(eye.point - camera);
    let end = select(camera + ray * reach, hit.point, hit.distance > 0.0);
    let length_m = length(end - camera);
    let end_depth = max(0.0, eye.surface - end.y);
    let start_depth = max(0.0, eye.surface - camera.y);
    var body = vec3(0.0);
    if hit.distance > 0.0 {
        body = hit_light(hit) * exp(-optics.downwelling_mirror.xyz * end_depth);
    }
    let surface = vec3(eye.point.x, eye.surface, eye.point.z);
    let incident=under_incident(surface);
    let light = water_path(body, incident, length_m, start_depth, end_depth);
    let shaft_light = shaft_scattering(uv, eye.surface, ray, length_m, start_depth, end_depth);
    let clear=combine_underwater_light(light, shaft_light, surface, length_m, start_depth, end_depth);
    return entrained_path(clear,incident,ray,length_m,eye,end_depth);
}

@fragment fn underwater_fragment(@builtin(position) clip: vec4<f32>) -> Output {
    let pixel = vec2<u32>(clip.xy);
    let uv = optics_uv(pixel);
    let eye = read_lens(pixel);
    let pixel_height = max(fwidth(eye.signed_depth), 0.00001);
    let coverage = lens_coverage(eye.signed_depth, pixel_height);
    if coverage == 0.0 { discard; }
    let medium = water_to_gather(eye, uv);
    let ray = normalize(eye.point - view.camera_xyz_time.xyz);
    // On a river the exposed sheet already grades into the medium
    // above the cut. Continue that grazing reflection across the wet
    // side. Grading it again against the unlit bed shows a dotted line
    // as the first covered pixel changes rows.
    let river = eye.signed_depth < 3.0 * pixel_height && river_meniscus(eye.point.xz);
    let meniscus = select(4.0 * coverage * (1.0 - coverage),
        0.2 * (1.0 - smoothstep(0.0, 3.0 * pixel_height, eye.signed_depth)), river);
    let colour = mix(medium, lens_grazing_light(ray), meniscus * 0.65);
    let alpha = select(coverage, 1.0, river);
    return Output(vec4(colour * environment_storage_scale(), alpha), vec2(0.0), meniscus);
}

fn interface_fresnel(cosine: f32, transmitted: f32) -> f32 {
    let perpendicular = (WATER_INDEX * cosine - transmitted) / (WATER_INDEX * cosine + transmitted);
    let parallel = (cosine - WATER_INDEX * transmitted) / (cosine + WATER_INDEX * transmitted);
    return 0.5 * (perpendicular * perpendicular + parallel * parallel);
}

fn air_path_to(light: vec3<f32>, start: vec3<f32>, end: vec3<f32>, uv: vec2<f32>) -> vec3<f32> {
    let camera = view.camera_xyz_time.xyz;
    let end_air = environment_aerial(end, uv);
    let start_air = environment_aerial(camera + normalize(end - camera) * length(start - camera), uv);
    let inverse = 1.0 / max(start_air.transmission, vec3(0.001));
    return light * min(vec3(1.0), end_air.transmission * inverse)
        + max(vec3(0.0), end_air.scatter - start_air.scatter) * inverse;
}

// Estimate the unseen bed's underwater-lit radiance from submerged opaque
// geometry already gathered in this frame. Returns zero when no submerged
// geometry is gathered, so an empty gather or dry-only scene contributes
// nothing. The map's bed height never supplies colour.
fn gathered_bed_light(world: vec3<f32>, target_u: f32) -> vec3<f32> {
    let taps = array<vec2<f32>, 6>(
        vec2(0.18, 0.74), vec2(0.50, 0.74), vec2(0.82, 0.74),
        vec2(0.18, 0.92), vec2(0.50, 0.92), vec2(0.82, 0.92),
    );
    var sum_light = vec3(0.0);
    var sum_weight = 0.0;
    var raw_coverage = 0.0;
    for (var i = 0u; i < 6u; i++) {
        let uv = taps[i];
        let sample = gather_at(uv);
        if sample.distance <= 0.0 || registered_source(sample) { continue; }
        let sub = world.y - sample.point.y;
        let submerged = smoothstep(0.01, 0.08, sub);
        if submerged <= 0.0 { continue; }
        let dx = (uv.x - target_u) / 0.45;
        let horiz = 0.35 + 0.65 * exp(-dx * dx);
        let w = sample.edge * submerged * horiz;
        let sample_light = hit_light(sample) * exp(-optics.downwelling_mirror.xyz * sub);
        sum_light += sample_light * w;
        sum_weight += w;
        raw_coverage += sample.edge * submerged;
    }
    if sum_weight <= 0.0 { return vec3(0.0); }
    let coverage = smoothstep(0.0, 1.5, raw_coverage);
    return (sum_light / sum_weight) * coverage;
}

fn underside_light(world: vec3<f32>, n: vec3<f32>, v: vec3<f32>, variance: f32,
    footprint: f32, foam: f32, eye: LensPoint) -> vec3<f32> {
    let normal = select(n, -n, dot(n, v) < 0.0);
    let cosine = clamp(dot(normal, v), 0.0001, 1.0);
    let critical = sqrt(1.0 - 1.0 / (WATER_INDEX * WATER_INDEX));
    let rough = min(0.15, sqrt(variance) * 0.75);
    let boundary = max(0.001, rough);
    let window = smoothstep(critical - boundary, critical + boundary, cosine);
    let incident = under_incident(world);
    let reach = optics.reach_slope_scene.x;
    let scenery = OpticsBody(vec4(0.0), vec4(0.0));
    // The receiving mask was built for rays from above. Rays from below
    // can meet any visible body, including one enclosing their origin.
    let bodies = (1u << u32(optics.reach_slope_scene.w)) - 1u;
    var transmitted = vec3(0.0);
    var transmission = 0.0;
    if window > 0.0 {
        let c = max(cosine, critical + 0.0001);
        let out_cos = sqrt(max(0.0, 1.0 - WATER_INDEX * WATER_INDEX * (1.0 - c * c)));
        let ray = normalize(-v * WATER_INDEX + (WATER_INDEX * cosine - out_cos) * normal);
        var body = empty_hit();
        if BODY_OPTICS {
            body = trace_bodies(world, ray, reach, bodies, 1.0);
        }
        let scene_reach = select(reach, dot(body.point - world, ray), body.edge >= 1.0);
        let hit = trace(world, ray, vec2(0.03, scene_reach), scenery, false, vec2(0.0), 1.0);
        transmitted = environment_sky_radiance(normalize(vec3(ray.x, max(0.001, ray.y), ray.z)));
        // Both sources can contribute where a body hit fades. Composite the
        // nearer source last so scenery behind the hull cannot erase it.
        let body_along = dot(body.point - world, ray);
        let scene_along = dot(hit.point - world, ray);
        var back = hit;
        var front = body;
        if hit.distance > 0.0 && scene_along < body_along {
            back = body;
            front = hit;
        }
        transmitted = refracted_air_hit(transmitted, back, world);
        transmitted = refracted_air_hit(transmitted, front, world);
        transmission = window * (1.0 - interface_fresnel(c, out_cos));
    }
    let reflected = reflect(-v, normal);
    let reflection_reach = min(reach, optics.extinction_sight.w);
    let bank = bank_crossing(world, reflected, reflection_reach);
    var body = empty_hit();
    if BODY_OPTICS {
        body = trace_bodies(world, reflected, bank + 0.06, bodies, -1.0);
    }
    let body_along = dot(body.point - world, reflected);
    let scene_reach = select(bank + 0.06, body_along, body.edge >= 1.0);
    let hit = trace(world, reflected, vec2(0.03, scene_reach), scenery, false, vec2(0.0), -1.0);
    let depth = max(0.0, -reflected.y * bank);
    let screen_uv = optics_project(world).xy;
    let unseen_bed = gathered_bed_light(world, clamp(screen_uv.x, 0.0, 1.0));
    var reflected_light = water_path(unseen_bed, incident, bank, 0.0, depth);
    // A body trace brackets its near face inside the box. For scenery, also
    // fade single-texel hits whose reflected footprint the texel cannot resolve,
    // and fade screen-space bed hits smoothly near the viewport border so shallow
    // TIR reflections never form a rectangular cutout.
    let angular_width = clamp(4.0 * sqrt(variance), 0.01, 0.28);
    let clearance = smoothstep(0.0, angular_width, -reflected.y);
    let scene_distance = length(hit.point - world);
    let spread = (footprint + scene_distance * angular_width) / max(1.0, 0.5 * scene_distance);
    let uv_hit = optics_uv(hit.pixel);
    let border = min(min(uv_hit.x, 1.0 - uv_hit.x), min(uv_hit.y, 1.0 - uv_hit.y));
    let edge_fade = smoothstep(0.0, 0.14, border);
    let coherence = (1.0 - smoothstep(0.018, 0.065, spread)) * edge_fade;
    if hit.distance > 0.0 && dot(hit.point - world, reflected) < body_along {
        reflected_light = reflected_water_hit(reflected_light, body, world, incident, clearance);
        reflected_light = reflected_water_hit(reflected_light, hit, world, incident, clearance * coherence);
    } else {
        reflected_light = reflected_water_hit(reflected_light, hit, world, incident, clearance * coherence);
        reflected_light = reflected_water_hit(reflected_light, body, world, incident, clearance);
    }
    let light = mix(reflected_light, transmitted, transmission);
    let ceiling = incident * vec3(0.72, 0.83, 0.85) / 3.14159265;
    let camera = view.camera_xyz_time.xyz;
    let length_m = length(world - camera);
    let start_depth = max(0.0, eye.surface - camera.y);
    let path_light = water_path(mix(light, ceiling, foam), incident, length_m, start_depth, 0.0);
    let shaft_light = shaft_scattering(screen_uv, eye.surface, -v, length_m, start_depth, 0.0);
    let clear=combine_underwater_light(path_light, shaft_light, world, length_m, start_depth, 0.0);
    return entrained_path(clear,incident,-v,length_m,eye,0.0);
}

fn refracted_air_hit(background: vec3<f32>, hit: GatherHit, world: vec3<f32>) -> vec3<f32> {
    if hit.distance <= 0.0 { return background; }
    return mix(background, air_path_to(hit_light(hit), world, hit.point, optics_uv(hit.pixel)), hit.edge);
}

fn reflected_water_hit(
    background: vec3<f32>, hit: GatherHit, world: vec3<f32>, incident: vec3<f32>, weight: f32,
) -> vec3<f32> {
    if hit.distance <= 0.0 { return background; }
    let distance = length(hit.point - world);
    let depth = max(0.0, world.y - hit.point.y);
    let source = hit_light(hit) * exp(-optics.downwelling_mirror.xyz * depth);
    return mix(background, water_path(source, incident, distance, 0.0, depth), hit.edge * weight);
}

fn water_underside(input: VertexOut, n: vec3<f32>, v: vec3<f32>, variance: f32, foam: f32) -> vec4<f32> {
    let eye = read_lens(vec2<u32>(input.clip.xy));
    let pixel_depth = max(fwidth(eye.signed_depth), 0.00001);
    let footprint = max(length(dpdx(input.world)), length(dpdy(input.world)));
    let coverage = lens_coverage(eye.signed_depth, pixel_depth);
    if coverage == 0.0 {
        // Blend into the submerged view over a 3 mm meniscus, bounded
        // in screen space. Only the visible sheet carries this rim.
        let width = min(0.003, 16.0 * pixel_depth);
        if eye.signed_depth <= -width || !river_meniscus(eye.point.xz) { return vec4(0.0); }
        let edge = smoothstep(-width, 0.0, eye.signed_depth);
        let medium = water_to_gather(eye, optics_uv(vec2<u32>(input.clip.xy)));
        let reflection = water_fresnel(clamp(dot(n, v), 0.0, 1.0));
        let light = mix(medium, lens_grazing_light(-v), 0.13 * edge + reflection * 1.5 * edge * (1.0 - edge));
        return vec4(light * environment_storage_scale(), edge);
    }
    let light = underside_light(input.world, n, v, variance, footprint, foam, eye);
    let colour = mix(lens_grazing_light(-v), light, coverage);
    return vec4(colour * environment_storage_scale(), coverage);
}
