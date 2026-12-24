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
    //SHADOW_FIELD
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
    //SHADOW_WRITE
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
    //SHADOW_READ
    return output;
}

struct GroundSurface {
    colour: vec3<f32>,
    occlusion: f32,
    normal: vec3<f32>,
    roughness: f32,
    metal: f32,
    varies: f32,
}

// Near ground: two soils and a share at each corner of the triangle. Equal ones are merged, and the
// three there is most of are shown.
fn ground_near_look(layer: u32, local: vec2<f32>, at: vec2<f32>, dx: vec2<f32>, dy: vec2<f32>) -> GroundLook {
    let cell = clamp(vec2<i32>(floor(local)), vec2(0), vec2(63));
    let f = clamp(local - vec2<f32>(cell), vec2(0.0), vec2(1.0));
    let east = f.x > f.y;
    let corners = vec3(
        textureLoad(ground_near, cell, layer, 0).r,
        textureLoad(ground_near, cell + select(vec2(0, 1), vec2(1, 0), east), layer, 0).r,
        textureLoad(ground_near, cell + vec2(1), layer, 0).r);
    let most = corners & vec3(255u);
    let less = (corners >> vec3(8u)) & vec3(255u);
    if all(most == most.xxx) && all(less == most.xxx) { return ground_soil(most.x, at, dx, dy); }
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
    return ground_meet(ids, shares, at, dx, dy);
}

// Texels of a painted page: its cells, and as many again as two cells past either edge.
const GROUND_TEXELS: f32 = 272.0;

// Far ground, from a page's picture. One that is still coarse is read no more sharply than it is.
fn ground_far_look(layer: u32, cells: vec2<f32>, dx: vec2<f32>, dy: vec2<f32>, blur: f32) -> GroundSurface {
    let uv = (cells + 2.0) * 4.0 / GROUND_TEXELS;
    let least = blur / GROUND_TEXELS;
    let across = dx * (4.0 / GROUND_TEXELS);
    let down = dy * (4.0 / GROUND_TEXELS);
    let wide = across * max(1.0, least / max(length(across), 1e-9));
    let deep = down * max(1.0, least / max(length(down), 1e-9));
    let first = textureSampleGrad(ground_painted, ground_paint_sampler, uv, layer * 2u, wide, deep);
    let second = textureSampleGrad(ground_painted, ground_paint_sampler, uv, layer * 2u + 1u, wide, deep);
    let flat_part = second.xy * 2.0 - 1.0;
    let normal = vec3(flat_part.x, sqrt(max(1.0 - dot(flat_part, flat_part), 0.0)), flat_part.y);
    return GroundSurface(first.rgb * first.rgb, first.a, normal, second.z,
        saturate(second.w * 4.0 - 3.0), min(second.w, 0.7) / 0.7);
}

fn ground_surface(input: GroundOutput) -> GroundSurface {
    let bias = exp2(view.mip_bias);
    let dx = dpdx(input.world_position.xz) * bias;
    let dy = dpdy(input.world_position.xz) * bias;
    let level = input.picture.x;
    let stride = f32(1u << level) * ground.cell;
    let blur = vec2<f32>(vec2(input.picture.w & 255u, (input.picture.w >> 8u) & 255u)) / 32.0;
    var surface: GroundSurface;
    if level == 0u {
        // Whole pictures of soils from the world's own middle, so that pages meet.
        let look = ground_near_look(input.picture.y, input.uv, input.world_position.xz, dx, dy);
        let up = normalize(input.normal);
        surface.colour = look.colour;
        surface.occlusion = look.occlusion;
        surface.normal = normalize(vec3(up.xz - look.rise * up.y, up.y).xzy);
        surface.roughness = look.roughness;
        surface.metal = look.metal;
        surface.varies = look.varies;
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
    }
    if surface.varies > 0.0 {
        // Near and far alike, so nothing in it changes as ground comes near.
        let vary = ground_vary(input.world_position.xz, dx, dy);
        surface.colour *= ground_tint(vary, surface.varies);
        let rise = vary.rise * surface.varies;
        let up = surface.normal;
        surface.normal = normalize(vec3(up.x - rise.x * up.y, up.y, up.z - rise.y * up.y));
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
    let colour = shade_texels(plain, receiver, front_facing, shadowed, material, surface.normal,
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
