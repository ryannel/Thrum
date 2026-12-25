// Blades of grass in the scene's own light.
struct GrassRow {
    @location(0) root: vec3<f32>,
    @location(1) size: vec2<f32>,
    @location(2) faces: vec2<f32>,
    @location(3) leans: vec2<f32>,
    @location(4) leant: vec2<f32>,
    @location(5) colour: vec4<f32>,
    @location(6) ground: vec4<f32>,
    @location(7) parts: u32,
}
struct GrassOutput {
    @builtin(position) position: vec4<f32>,
    // Across it from -1 to 1 or 2 for a petal, along it from 0 to 1, and how much of the light there
    // is a meadow's.
    @location(0) place: vec3<f32>,
    @location(1) @interpolate(flat) colour: vec3<f32>,
    @location(2) normal: vec3<f32>,
    @location(3) world_position: vec3<f32>,
    @location(4) clip_delta: vec4<f32>,
    @location(5) @interpolate(flat) history_valid: u32,
    @location(6) current_clip: vec4<f32>,
    // The ground's normal, and how dry it is.
    @location(7) @interpolate(flat) ground: vec4<f32>,
}

struct GrassCurve { at: vec3<f32>, along: vec3<f32> }

// A blade is an arc of its own length, however far its tip leans.
fn grass_curve(lean: vec2<f32>, long: f32, along: f32) -> GrassCurve {
    let turn = max(length(lean), 1e-3);
    let way = lean / turn;
    let here = turn * along;
    let out = long * (1.0 - cos(here)) / turn;
    let up = long * sin(here) / turn;
    return GrassCurve(vec3(way.x * out, up, way.y * out), vec3(way.x * sin(here), cos(here), way.y * sin(here)));
}

fn grass_out(row: GrassRow, world: vec4<f32>, was: vec3<f32>) -> GrassOutput {
    var output: GrassOutput;
    output.position = view.view_proj * world;
    output.current_clip = view.unjittered_view_proj * world;
    output.world_position = world.xyz;
    let up = sqrt(max(1.0 - dot(row.ground.xy, row.ground.xy), 0.0));
    output.ground = vec4(row.ground.x, up, row.ground.y, row.ground.z);
    output.colour = row.colour.rgb * row.colour.rgb;
    output.history_valid = ground.history & (row.parts >> 8u);
    output.clip_delta = select(vec4(0.0), (view.previous_view_proj - view.unjittered_view_proj) * world
        + view.previous_view_proj * vec4(was, 0.0), output.history_valid != 0u);
    return output;
}

@vertex fn grass_vertex(@builtin(vertex_index) index: u32, row: GrassRow) -> GrassOutput {
    let parts = row.parts & 255u;
    let along = f32(index >> 1u) / f32(parts);
    let side = select(f32(index & 1u) * 2.0 - 1.0, 0.0, index == 2u * parts);
    let curve = grass_curve(row.leans, row.size.x, along);
    let middle = row.root + curve.at;
    let v = normalize(view.camera_xyz_time.xyz - middle);
    // Its width lies across the way it faces. One seen edge on turns toward the eye a little, or
    // it would be gone.
    var across = vec3(-row.faces.y, 0.0, row.faces.x);
    let seen = normalize(cross(curve.along, v) + vec3(1e-6, 0.0, 0.0));
    let shows = dot(across, seen);
    across = normalize(across + seen * select(-1.0, 1.0, shows >= 0.0) * (1.0 - abs(shows)) * 1.2);
    // Broad below and pointed above. One of a single stretch is a triangle of the same area.
    let tapers = select(sqrt(1.0 - along) * (0.72 + 0.28 * min(along * 4.0, 1.0)), 1.36, parts == 1u);
    // No part of it is much thinner than a pixel, or it would break into dots. A picture drawn smaller
    // than it is shown has fewer pixels to put together again, so there it is as much broader.
    let fewer = clamp(exp2(-1.0 - view.mip_bias), 1.0, 1.6);
    let least = fewer * ground.grass_pixel * distance(view.camera_xyz_time.xyz, middle);
    let half = 0.5 * max(max(row.size.y, least) * tapers, 0.7 * least * step(along, 0.99)) * side;
    let world = vec4(middle + across * half, 1.0);
    var output = grass_out(row, world, grass_curve(row.leant, row.size.x, along).at - curve.at);
    // Round across, so that it is not lit as one flat strip.
    output.normal = cross(across, curve.along) + across * side * 0.45;
    output.place = vec3(side, along, row.colour.a);
    return output;
}

// The flower on the tip of a blade: six petals in a shallow cup, or one square seen from far off.
@vertex fn grass_flower_vertex(@builtin(vertex_index) index: u32, row: GrassRow) -> GrassOutput {
    let curve = grass_curve(row.leans, row.size.x, 1.0);
    let middle = row.root + curve.at;
    let v = normalize(view.camera_xyz_time.xyz - middle);
    let away = distance(view.camera_xyz_time.xyz, middle);
    let small = row.size.y < 2.2 * ground.grass_pixel * away;
    let petal = index / 6u;
    let corner = array<u32, 6>(0u, 1u, 2u, 0u, 2u, 3u)[index % 6u];
    let up = normalize(mix(normalize(curve.along + vec3(0.0, 0.6, 0.0)), v, select(0.25, 1.0, small)));
    let east = normalize(cross(up, vec3(row.faces.y, 0.0, -row.faces.x)) + vec3(1e-5, 0.0, 0.0));
    let south = cross(east, up);
    let turn = GRASS_TURN * f32(petal) / 6.0;
    var out = vec2(0.0);
    var lift = 0.0;
    if small {
        let place = vec2(f32((corner + 1u) & 2u), f32(corner & 2u)) - 1.0;
        out = place * 0.8 * f32(petal == 0u);
    } else {
        let far = array<f32, 4>(0.12, 0.72, 1.0, 0.72)[corner];
        let aside = array<f32, 4>(0.0, -0.42, 0.0, 0.42)[corner];
        out = vec2(cos(turn + aside), sin(turn + aside)) * far;
        lift = 0.34 * far * far;
    }
    let world = vec4(middle + (east * out.x + south * out.y + up * lift) * row.size.y, 1.0);
    var output = grass_out(row, world, grass_curve(row.leant, row.size.x, 1.0).at - curve.at);
    output.normal = up - (east * out.x + south * out.y) * 0.6;
    output.place = vec3(2.0, 0.85, row.colour.a);
    return output;
}

// The scene's light on a blade. Blades are a pixel or two wide, so most pixels of them are worked
// out for two or three at once. What only shows on a broad surface is left out: reflections found on
// the screen, contact and the light of what lies beside it. The sky's gloss is a fit to the scene's
// own, with the light that arrives there for its colour.
fn grass_radiance(input: GrassOutput, colour: vec3<f32>, rough: f32, normal: vec3<f32>,
    v: vec3<f32>, open: f32, lit: vec3<f32>) -> vec4<f32> {
    let faces = max(dot(normal, v), 0.0);
    let fit = rough * vec4(-1.0, -0.0275, -0.572, 0.022) + vec4(1.0, 0.0425, 1.04, -0.04);
    let bent = min(fit.x * fit.x, exp2(-9.28 * faces)) * fit.x + fit.y;
    let gloss = 0.04 * (fit.z - 1.04 * bent) + fit.w + 1.04 * bent;
    let sky = ambient_irradiance(normal, input.world_position, input.position) * open / 3.14159265;
    let all = lit + mix(colour, vec3(1.0), gloss) * sky
        + grass_lamps(colour, rough, normal, v, input.world_position, input.position, input.ground.xyz);
    let seen = aerial_colour(select(vec3(0.0), all, all >= vec3(0.0)), input.world_position, input.position);
    return vec4(clamp(seen * scene_storage_scale(), vec3(0.0), vec3(MAX_FINITE_HALF)), 1.0);
}

// One that leans to a Sun ahead may turn from the eye, and nothing would light it. It is brought just
// round, as the scene does with every surface.
fn grass_faced(normal: vec3<f32>, v: vec3<f32>) -> vec3<f32> {
    return normalize(normal + v * max(0.02 - dot(normal, v), 0.0));
}

fn grass_shade(input: GrassOutput, shadowed: bool) -> FragmentOutput {
    var plain: VertexOutput;
    plain.position = input.position;
    plain.normal = input.ground.xyz;
    plain.world_position = input.world_position;
    plain.clip_delta = input.clip_delta;
    plain.history_valid = input.history_valid;
    plain.current_clip = input.current_clip;
    let v = normalize(view.camera_xyz_time.xyz - input.world_position);
    let sun = light.direction_to_light.xyz;
    let far = input.place.z;
    let along = input.place.y;
    let slope = input.ground.xyz;
    var n = normalize(input.normal);
    if dot(n, v) < 0.0 { n = -n; }
    // Blades stand in one another's shade, deeper where the Sun is low, and hide the sky below.
    let deep = 1.0 - along;
    let high = max(dot(slope, sun), 0.0);
    let reached = exp(-0.9 * deep * deep / (0.25 + high)) * smoothstep(-0.06, 0.03, dot(slope, sun));
    let open = mix(0.42, 1.0, along * (2.0 - along));
    let canopy = grass_canopy(input.colour, slope, v, sun);
    let rough = mix(0.42, 0.62, input.ground.w);
    // A blade is lighter towards its tip. A petal is one colour, and gives back less than falls on it.
    let bright = select(0.80 + 0.55 * along, 0.72, input.place.x > 1.5);
    let colour = input.colour * bright;
    let normal = grass_faced(normalize(n + slope * 0.25), v);
    let level = grass_faced(canopy.normal, v);
    var arrives = vec3(0.0);
    if high > 0.0 || far < 1.0 {
        var seen = 1.0;
        if shadowed { seen = grass_sun(input.world_position, slope); }
        arrives = sun_irradiance(input.world_position) * grass_clouds(input.world_position) * seen;
    }
    let h = normalize(sun + v + n * 1e-4);
    let fresnel = pow(clamp(1.0 - dot(v, h), 0.0, 1.0), 5.0) * 0.5;
    var lit = direct_brdf(colour, 0.0, rough, normal, sun, v, arrives, h, fresnel);
    // Edge on, a small mirror would throw back the whole Sun, which no soft blade does.
    lit = min(lit, (colour / 3.14159265 + 0.05) * arrives);
    // What comes through a blade from the Sun on its other side is yellower than what it throws back.
    // Petals lie over one another and let less of it through.
    let through = max(-dot(n, sun), 0.0) * mix(1.0, 0.6, input.ground.w)
        * select(1.0, 0.35, input.place.x > 1.5);
    lit += input.colour * vec3(1.9, 1.75, 0.45) * through * arrives / 3.14159265;
    // As a part of a whole meadow it is lit as the ground there is. Each is worked out by itself,
    // because a normal half way between the two may face no light at all.
    let whole = direct_brdf(canopy.colour, 0.0, 0.92, level, sun, v, arrives, h, 0.0);
    lit = mix(lit * reached, whole, far);
    let radiance = grass_radiance(input, mix(colour, canopy.colour, far), mix(rough, 0.92, far),
        normalize(mix(normal, level, far)), v, mix(open, canopy.occlusion, far), lit);
    return FragmentOutput(radiance, motion_vector(plain), select(0.0, 1.0, plain.history_valid == 0u));
}

@fragment fn grass_fragment(input: GrassOutput) -> FragmentOutput {
    return grass_shade(input, false);
}
@fragment fn grass_shadowed_fragment(input: GrassOutput) -> FragmentOutput {
    return grass_shade(input, true);
}
