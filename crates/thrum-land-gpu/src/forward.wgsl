// The ground as the scene's own light finds it.
struct GroundOutput {
    @builtin(position) @invariant position: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) @interpolate(flat) material: u32,
    @location(2) normal: vec3<f32>,
    @location(3) world_position: vec3<f32>,
    @location(4) clip_delta: vec4<f32>,
    @location(5) @interpolate(flat) history_valid: u32,
    @location(6) current_clip: vec4<f32>,
    @location(8) @interpolate(flat) plant_cover: vec2<f32>,
    @location(9) slid: f32,
    @location(10) @interpolate(flat) corner: vec2<i32>,
    // The page's level, its soils or picture, the coarser page's picture, how sharp both are.
    @location(11) @interpolate(flat) picture: vec4<u32>,
    // The plane a vertex lies on, for a Sun that is traced by rays.
    @location(12) surface: vec4<f32>,
}

@group(2) @binding(6) var ground_near: texture_2d_array<u32>;
@group(2) @binding(7) var ground_painted: texture_2d_array<f32>;
@group(2) @binding(8) var ground_paint_sampler: sampler;

@vertex fn ground_vertex(@builtin(vertex_index) index: u32, square: GroundPatch) -> GroundOutput {
    let point = ground_point(index, square);
    let world = vec4(point.world, 1.0);
    var output: GroundOutput;
    output.position = view.view_proj * world;
    output.current_clip = view.unjittered_view_proj * world;
    output.world_position = point.world;
    output.normal = point.normal;
    output.uv = point.local;
    output.history_valid = ground.history;
    // It stands still: last frame's place comes from last frame's camera.
    output.clip_delta = select(vec4(0.0),
        (view.previous_view_proj - view.unjittered_view_proj) * world, ground.history != 0u);
    output.slid = point.slid;
    output.corner = square.corners.zw;
    output.picture = vec4(square.shape.x, square.picture.xyz);
    // From the land's own corner, so that small triangles far from the middle keep their gap.
    let from_corner = vec3(point.local.x, point.world.y, point.local.y) * vec3(ground.cell, 1.0, ground.cell);
    output.surface = vec4(from_corner, dot(from_corner, point.normal));
    return output;
}

fn ground_plain(input: GroundOutput) -> VertexOutput {
    var output: VertexOutput;
    output.position = input.position;
    output.uv = input.uv;
    output.material = input.material;
    output.normal = input.normal;
    output.world_position = input.world_position;
    output.clip_delta = input.clip_delta;
    output.history_valid = input.history_valid;
    output.current_clip = input.current_clip;
    output.plant_cover = input.plant_cover;
    return ground_receives(output, input.surface);
}

struct GroundSurface {
    colour: vec3<f32>,
    occlusion: f32,
    normal: vec3<f32>,
    roughness: f32,
    metal: f32,
    varies: f32,
    // How much of it is lit as standing grass, and how much of it has any.
    grass: f32,
    grown: f32,
}

// Near ground: two soils and a share at each corner of the triangle. Equal ones are merged, and the
// three there is most of are shown.
fn ground_near_look(layer: u32, local: vec2<f32>, place: GroundPlace) -> GroundLook {
    let cell = clamp(vec2<i32>(floor(local)), vec2(0), vec2(63));
    let f = clamp(local - vec2<f32>(cell), vec2(0.0), vec2(1.0));
    let east = f.x > f.y;
    let corners = vec3(
        textureLoad(ground_near, cell, layer, 0).r,
        textureLoad(ground_near, cell + select(vec2(0, 1), vec2(1, 0), east), layer, 0).r,
        textureLoad(ground_near, cell + vec2(1), layer, 0).r);
    let most = corners & vec3(255u);
    let less = (corners >> vec3(8u)) & vec3(255u);
    if all(most == most.xxx) && all(less == most.xxx) { return ground_soil(most.x, place); }
    let share = vec3<f32>((corners >> vec3(16u)) & vec3(255u)) / 255.0;
    let first = 1.0 - max(f.x, f.y);
    let last = min(f.x, f.y);
    let weights = vec3(first, 1.0 - first - last, last);
    var ids = vec3(999u);
    var shares = vec3(0.0);
    for (var index = 0u; index < 6u; index++) {
        let id = select(less[index % 3u], most[index % 3u], index < 3u);
        if any(ids == vec3(id)) { continue; }
        let held = dot(select(vec3(0.0), weights * (1.0 - share), most == vec3(id))
            + select(vec3(0.0), weights * share, less == vec3(id)), vec3(1.0));
        if held > shares.x { ids = vec3(id, ids.xy); shares = vec3(held, shares.xy); }
        else if held > shares.y { ids = vec3(ids.x, id, ids.y); shares = vec3(shares.x, held, shares.y); }
        else if held > shares.z { ids.z = id; shares.z = held; }
    }
    return ground_meet(ids, shares, place);
}

// Texels of a painted page: its cells, and as many again as two cells past either edge.
const GROUND_TEXELS: f32 = 272.0;

// What a pixel covers of a page's picture, made wider all round by so much. Its two ways may lie
// nearly along each other, so the long and the short way across it are found first: a picture that is
// still coarse has nothing in its finer mips.
fn ground_widened(dx: vec2<f32>, dy: vec2<f32>, more: f32) -> mat2x2<f32> {
    let xx = dx.x * dx.x + dy.x * dy.x + more * more;
    let yy = dx.y * dx.y + dy.y * dy.y + more * more;
    let xy = dx.x * dx.y + dy.x * dy.y;
    let middle = 0.5 * (xx + yy);
    let apart = length(vec2(0.5 * (xx - yy), xy));
    let turn = 0.5 * atan2(2.0 * xy, xx - yy);
    let along = vec2(cos(turn), sin(turn));
    return mat2x2(along * sqrt(middle + apart),
        vec2(-along.y, along.x) * sqrt(max(middle - apart, more * more)));
}

// How light a page's ground is over some twenty cells, and how open to the sky. Its coarsest mip is
// two cells wide, so this is nine reads of that one.
fn ground_mean(layer: u32, cells: vec2<f32>) -> vec2<f32> {
    let uv = (cells + 2.0) * 4.0 / GROUND_TEXELS;
    var mean = textureSampleLevel(ground_painted, ground_paint_sampler, uv, layer * 2u, 3.0);
    for (var side = 0u; side < 8u; side++) {
        let turn = 0.4 + f32(side) * 0.7853982;
        let aside = vec2(cos(turn), sin(turn)) * select(16.0, 40.0, (side & 1u) == 1u);
        mean += textureSampleLevel(ground_painted, ground_paint_sampler, uv + aside / GROUND_TEXELS,
            layer * 2u, 3.0);
    }
    mean /= 9.0;
    return vec2(dot(mean.rgb * mean.rgb, vec3(0.3, 0.6, 0.1)), min(mean.a / 0.75, 1.0));
}

// How a page's ground leans within so much of its picture.
fn ground_leans(layer: u32, cells: vec2<f32>, wide: f32) -> vec3<f32> {
    let uv = (cells + 2.0) * 4.0 / GROUND_TEXELS;
    let leans = textureSampleGrad(ground_painted, ground_paint_sampler, uv, layer * 2u + 1u,
        vec2(wide, 0.0), vec2(0.0, wide)).xy * 2.0 - 1.0;
    return vec3(leans.x, sqrt(max(1.0 - dot(leans, leans), 0.0)), leans.y);
}

// Far ground, from a page's picture. One that is still coarse is read no more sharply than it is.
fn ground_far_look(layer: u32, cells: vec2<f32>, dx: vec2<f32>, dy: vec2<f32>, blur: f32) -> GroundSurface {
    let uv = (cells + 2.0) * 4.0 / GROUND_TEXELS;
    var wide = dx * (4.0 / GROUND_TEXELS);
    var deep = dy * (4.0 / GROUND_TEXELS);
    if blur > 1.0 {
        let both = ground_widened(wide, deep, 1.08 * sqrt(blur * blur - 1.0) / GROUND_TEXELS);
        wide = both[0];
        deep = both[1];
    }
    let first = textureSampleGrad(ground_painted, ground_paint_sampler, uv, layer * 2u, wide, deep);
    let second = textureSampleGrad(ground_painted, ground_paint_sampler, uv, layer * 2u + 1u, wide, deep);
    let flat_part = second.xy * 2.0 - 1.0;
    let normal = vec3(flat_part.x, sqrt(max(1.0 - dot(flat_part, flat_part), 0.0)), flat_part.y);
    return GroundSurface(first.rgb * first.rgb, min(first.a / 0.75, 1.0), normal, second.z,
        saturate(second.w * 8.0 - 7.0), min(second.w, 0.75), saturate(first.a * 4.0 - 3.0), saturate(first.a * 4.0 - 3.0));
}

// The Sun lights no lump on a slope that it does not reach, and one that it only grazes no more
// than a little: what shades a slope is found for the slope and not for its lumps.
fn ground_lit(normal: vec3<f32>, slope: vec3<f32>) -> vec3<f32> {
    let sun = light.direction_to_light.xyz;
    let most = max(dot(slope, sun), 0.0) * 6.0;
    return normalize(normal - sun * max(dot(normal, sun) - most, 0.0));
}

fn ground_surface(input: GroundOutput) -> GroundSurface {
    let bias = exp2(view.mip_bias);
    let place = GroundPlace(input.world_position, normalize(input.normal),
        dpdx(input.world_position) * bias, dpdy(input.world_position) * bias);
    let dx = place.dx.xz;
    let dy = place.dy.xz;
    let level = input.picture.x;
    let stride = f32(1u << level) * ground.cell;
    // A page is painted from above, so its texels are drawn out down a cliff. There it is read as
    // coarsely across as they are long, and what is finer is laid from the side (`ground_vary`).
    let blur = vec2<f32>(vec2(input.picture.w & 255u, (input.picture.w >> 8u) & 255u)) / 32.0
        * max(0.85 / max(place.normal.y, 0.1), 1.0);
    let steep = smoothstep(0.80, 0.50, place.normal.y);
    let v = normalize(view.camera_xyz_time.xyz - input.world_position);
    // How far it is from being seen along: nothing or all.
    let squarely = smoothstep(0.15, 0.75, dot(place.normal, v));
    var surface: GroundSurface;
    if level == 0u {
        // Whole pictures of soils from the world's own middle, so that pages meet.
        let look = ground_near_look(input.picture.y, input.uv, place);
        surface.colour = look.colour;
        surface.occlusion = look.occlusion;
        surface.normal = normalize(place.normal - look.bends);
        surface.roughness = look.roughness;
        surface.metal = look.metal;
        surface.varies = look.varies;
        if look.grown > 0.0 {
            // Near by it lies in the shade of the blades on it. Farther off it takes over from them.
            let thinned = grass_fills(distance(input.world_position, ground.grass_eye),
                ground.grass_near, ground.grass_thins);
            // So does it from blades that a picture leaves out, as far as wider ones do not hide it.
            let far = 1.0 - (1.0 - thinned) * pow(max(ground.grass_wider, 1.0), -0.67);
            // The lower the Sun, the less of it comes down between them.
            let shade = mix(0.16, 0.62, saturate(light.direction_to_light.y * 1.3));
            surface.grown = look.grown;
            surface.grass = look.grown * far;
            surface.colour = mix(surface.colour * mix(1.0, shade, look.grown), look.leaf / look.grown,
                surface.grass);
            surface.normal = normalize(mix(surface.normal, place.normal, surface.grass));
        }
    } else {
        surface = ground_far_look(input.picture.y, input.uv / f32(1u << level), dx / stride,
            dy / stride, blur.x);
    }
    if input.slid > 0.0 {
        // The same ground as the coarser page has it, which is all there is once it has slid.
        let side = i32(128u << level);
        let inside = vec2<f32>(input.corner & vec2(side - 1)) + input.uv;
        let coarse = ground_far_look(input.picture.z, inside / f32(2u << level),
            dx / (2.0 * stride), dy / (2.0 * stride), blur.y);
        surface.colour = mix(surface.colour, coarse.colour, input.slid);
        surface.occlusion = mix(surface.occlusion, coarse.occlusion, input.slid);
        surface.normal = normalize(mix(surface.normal, coarse.normal, input.slid));
        surface.roughness = mix(surface.roughness, coarse.roughness, input.slid);
        surface.metal = mix(surface.metal, coarse.metal, input.slid);
        surface.varies = mix(surface.varies, coarse.varies, input.slid);
        surface.grass = mix(surface.grass, coarse.grass, input.slid);
        surface.grown = mix(surface.grown, coarse.grown, input.slid);
    }
    let painted = select(1.0, input.slid, level == 0u);
    // A blotch that is round on a rock face is a streak to who looks along it. On real rock what
    // stands out hides what is dark, so there it shows its mean.
    let rock = saturate(surface.varies * 2.0 - 0.5);
    let dull = rock * (1.0 - squarely);
    if max(steep, dull) * painted > 0.0 {
        let page = select(vec2(input.picture.y, level), vec2(input.picture.z, level + 1u), level == 0u);
        let inside = vec2<f32>(input.corner & vec2(i32(64u << page.y) - 1)) + input.uv;
        let cells = inside / f32(1u << page.y);
        // So are a cliff's gullies, which are as deep in a page's own normals. It leans as a wider
        // piece of it does.
        let leans = ground_leans(page.x, cells, 6.0 / GROUND_TEXELS);
        surface.normal = normalize(mix(surface.normal, leans, 0.85 * max(steep, dull) * painted));
        if dull > 0.02 {
            let mean = ground_mean(page.x, cells);
            let light = max(dot(surface.colour, vec3(0.3, 0.6, 0.1)), 1e-3);
            surface.colour *= mix(1.0, clamp(mean.x / light, 0.4, 2.5), 0.9 * dull * painted);
            surface.occlusion = mix(surface.occlusion, mean.y, 0.9 * dull * painted);
        }
    }
    if surface.varies > 0.0 {
        // Near and far alike, so nothing in it changes as ground comes near.
        let shows = mix(mix(mix(0.2, 0.05, rock), 0.5, surface.grass), 1.0, mix(squarely,
            smoothstep(0.05, 0.5, dot(place.normal, v)), surface.grass));
        let vary = ground_vary(ground_evened(place), surface.varies, surface.grass, painted, shows);
        surface.colour *= vary.tint;
        surface.normal = normalize(surface.normal - vary.bends * (1.0 - 0.7 * surface.grass)
            * mix(1.0, shows, rock * painted));
    }
    surface.normal = ground_lit(surface.normal, place.normal);
    if surface.grass > 0.0 {
        let canopy = grass_canopy(surface.colour, place.normal, v, light.direction_to_light.xyz);
        surface.colour = mix(surface.colour, canopy.colour, surface.grass);
        surface.normal = normalize(mix(surface.normal, canopy.normal, surface.grass));
        surface.occlusion = mix(surface.occlusion, canopy.occlusion, surface.grass);
        surface.roughness = mix(surface.roughness, 0.92, surface.grass);
    }
    return surface;
}

fn ground_shade(input: GroundOutput, front_facing: bool, shadowed: bool) -> OpaqueFragmentOutput {
    let surface = ground_surface(input);
    var plain = ground_plain(input);
    plain.normal = normalize(input.normal);
    var receiver = unshadowed_receiver(plain);
    if shadowed { receiver = forward_shadow_receiver(plain); }
    var material: MaterialRecord;
    material.base = vec4(1.0);
    material.surface = vec4(1.0);
    // From among blades little is thrown back along the ground, however low the Sun is.
    surface_sheen = 1.0 - surface.grown;
    let colour = shade_texels(plain, receiver, front_facing, shadowed, material,
        surface.normal,
        vec4(surface.colour, 1.0), vec4(surface.occlusion, surface.roughness, surface.metal, 1.0),
        vec4(0.0));
    return opaque_fragment_output(plain, colour);
}

@fragment fn ground_fragment(input: GroundOutput, @builtin(front_facing) front_facing: bool)
    -> OpaqueFragmentOutput {
    return ground_shade(input, front_facing, false);
}

@fragment fn ground_shadowed_fragment(input: GroundOutput, @builtin(front_facing) front_facing: bool)
    -> OpaqueFragmentOutput {
    return ground_shade(input, front_facing, true);
}
