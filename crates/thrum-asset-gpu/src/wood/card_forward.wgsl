// The card of a plant in a shaded view, after the scene's source and card.wgsl. WOOD_ACROSS and WOOD_UP, the
// squares that its corners make, precede this text.

struct WoodCard {
    @builtin(position) @invariant position: vec4<f32>,
    @location(0) world: vec3<f32>,
    @location(1) @interpolate(flat) place: vec4<f32>,
    @location(2) @interpolate(flat) turn: vec2<f32>,
    @location(3) @interpolate(flat) size: vec4<f32>,
    @location(4) @interpolate(flat) lean: vec4<f32>,
    @location(5) @interpolate(flat) views: vec3<u32>,
    @location(6) @interpolate(flat) shares: vec3<f32>,
    @location(7) @interpolate(flat) more: vec4<u32>,
}

// The pictures again, where the corners of a card may read them.
@group(3) @binding(8) var wood_colours: texture_2d_array<f32>;
@group(3) @binding(9) var wood_shapes: texture_2d_array<f32>;
@group(3) @binding(10) var wood_ends: sampler;

// How far before a point on the way of a ray the plant's surface lies about there, in its own metres.
// A card stands in relief by it, so what is in front of a trunk and under the crown stays in front.
fn wood_relief(at: vec3<f32>, along: vec3<f32>, size: vec4<f32>, choice: WoodChoice) -> f32 {
    // Texels of a sixteenth of a card, which hold some of a trunk and little beside it.
    let seen = wood_met(wood_colours, wood_shapes, wood_ends, at, along, size, choice, 4.0);
    // Where nothing shows, the card goes on through the middle of the plant.
    return dot(at - seen.at, along) * smoothstep(0.02, 0.15, seen.cover);
}

@vertex fn wood_card_vertex(@builtin(vertex_index) index: u32, plant: WoodPlant) -> WoodCard {
    let right = f32(index % (WOOD_ACROSS + 1u)) / f32(WOOD_ACROSS) * 2.0 - 1.0;
    let up = f32(index / (WOOD_ACROSS + 1u)) / f32(WOOD_UP) * 2.0 - 1.0;
    let scale = plant.place.w;
    let eye = view.camera_xyz_time.xyz;
    let middle = plant.place.xyz + wood_middle(plant.size) * scale;
    let away = eye - middle;
    let toward = away / max(length(away), 1e-3);
    let across = vec3(toward.z, 0.0, -toward.x);
    let side = across / max(length(across), 1e-5);
    let reach = wood_reach(plant.size, toward) * scale;
    let still = middle + side * right * reach.x + cross(toward, side) * up * reach.y;
    let leans = still + wood_leans(still.y - plant.place.y, plant.size.x * scale, plant.lean.xy);
    let far = max(distance(leans, eye), 1e-3);
    let along = (leans - eye) / far;
    var choice = wood_choose(wood_unturned(toward, plant.turn.xy));
    // The smaller it is on the screen, the more of it is the nearest view alone.
    let rows = transpose(view.unjittered_view_proj);
    let tall = reach.y * length(rows[1].xyz) / max(length(away), 1e-3);
    let alone = pow(choice.shares, vec3(mix(9.0, 1.0, smoothstep(0.012, 0.05, tall))));
    choice.shares = alone / (alone.x + alone.y + alone.z);
    // Towards the eye and not past it, so that the card covers what it covered.
    let nearer = min(scale * wood_relief(wood_unturned(still - plant.place.xyz, plant.turn.xy) / scale,
        wood_unturned(along, plant.turn.xy), plant.size, choice), 0.5 * far);
    var output: WoodCard;
    output.world = leans - along * nearer;
    output.position = view.view_proj * vec4(output.world, 1.0);
    output.place = plant.place;
    output.turn = plant.turn.xy;
    output.size = plant.size;
    output.lean = plant.lean;
    output.views = choice.views;
    output.shares = choice.shares;
    output.more = plant.more;
    return output;
}

// Seen from the plant as it stands without wind.
fn wood_seen(input: WoodCard) -> WoodSeen {
    let scale = input.place.w;
    let tall = input.size.x * scale;
    let eye = view.camera_xyz_time.xyz;
    let middle = input.place.xyz + wood_middle(input.size) * scale;
    let along = normalize(input.world - eye);
    // On the plane through its middle, where its height says how far it leans.
    let toward = normalize(eye - middle);
    let through = input.world + along * (dot(middle - input.world, toward) / dot(along, toward));
    let still = through - wood_leans(through.y - input.place.y, tall, input.lean.xy);
    let at = wood_unturned(still - input.place.xyz, input.turn) / scale;
    let ray = wood_unturned(along, input.turn);
    let metres = max(length(dpdx(through)), length(dpdy(through))) / scale * exp2(view.mip_bias);
    let level = wood_level(metres, input.size, wood_unturned(toward, input.turn));
    return wood_met(base_textures, normal_textures, material_sampler, at, ray, input.size,
        WoodChoice(input.views, input.shares), level);
}

// How much of a pixel must be plant for it to show. Where the texels are smaller than the pixels a
// noise stands for a crown's edge, which would else shrink with distance.
fn wood_cut(pixel: vec2<f32>, level: f32) -> f32 {
    let soft = 0.42 * clamp(level, 0.0, 1.0);
    return 0.5 + (plant_dither(wood_noise_at(pixel) + vec2(19.0, 7.0)) - 0.5) * 2.0 * soft;
}

fn wood_card_plain(input: WoodCard, seen: WoodSeen) -> VertexOutput {
    let scale = input.place.w;
    let tall = input.size.x * scale;
    let from_foot = wood_turned(seen.at, input.turn) * scale;
    let still = input.place.xyz + from_foot;
    let world = still + wood_leans(from_foot.y, tall, input.lean.xy);
    var output: VertexOutput;
    output.position = input.position;
    output.normal = wood_turned(seen.normal, input.turn);
    output.world_position = world;
    output.current_clip = view.unjittered_view_proj * vec4(world, 1.0);
    output.history_valid = input.more.y;
    output.plant_cover = vec2(0.0, 1.0);
    if input.more.y != 0u {
        let before = still + wood_leans(from_foot.y, tall, input.lean.zw);
        output.clip_delta = view.previous_view_proj * vec4(before, 1.0) - output.current_clip;
    }
    return wood_receives(output);
}

fn wood_card_shade(input: WoodCard, plain: VertexOutput, seen: WoodSeen, receiver: ShadowReceiver,
                   shadowed: bool) -> vec4<f32> {
    var material = materials[0];
    material.surface.x = wood_open(seen.at, input.size);
    material.transmission.w *= seen.leaf;
    material.emissive_cutoff = vec4(material.emissive_cutoff.rgb * scene_exposure.y, 0.0);
    surface_sheen = 1.0 - 0.8 * seen.leaf;
    let normal = wood_leaf_normal(plain.normal, plain.world_position, seen.leaf);
    return shade_texels(plain, receiver, true, shadowed, material, normal,
        vec4(seen.colour * wood_tint(input.more.z), 1.0), vec4(1.0), vec4(1.0));
}
