// The card of a plant in a shaded view, after the scene's source and card.wgsl.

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

@vertex fn wood_card_vertex(@builtin(vertex_index) index: u32, plant: WoodPlant) -> WoodCard {
    // Four steps up a strip, so that the lean curves it.
    var corners = array<vec2<f32>, 6>(vec2(-1.0, 0.0), vec2(1.0, 0.0), vec2(1.0, 1.0),
        vec2(-1.0, 0.0), vec2(1.0, 1.0), vec2(-1.0, 1.0));
    let corner = corners[index % 6u];
    let right = corner.x;
    let up = (f32(index / 6u) + corner.y) / 2.0 - 1.0;
    let scale = plant.place.w;
    let eye = view.camera_xyz_time.xyz;
    let middle = plant.place.xyz + wood_middle(plant.size) * scale;
    let away = eye - middle;
    let toward = away / max(length(away), 1e-3);
    let across = vec3(toward.z, 0.0, -toward.x);
    let side = across / max(length(across), 1e-5);
    let reach = wood_reach(plant.size, toward) * scale;
    // Nearer the eye than its middle, or a slope would cut its foot off.
    let pulled = min(reach.y * abs(toward.y) + 0.5 * reach.x, 0.5 * length(away));
    let nearer = 1.0 - pulled / max(length(away), 1e-3);
    let flat_at = middle + (side * right * reach.x + cross(toward, side) * up * reach.y) * nearer
        + toward * pulled;
    let through = eye + (flat_at - eye) / nearer;
    let lean = wood_leans(through.y - plant.place.y, plant.size.x * scale, plant.lean.xy);
    var output: WoodCard;
    output.world = flat_at + lean * nearer;
    output.position = view.view_proj * vec4(output.world, 1.0);
    output.place = plant.place;
    output.turn = plant.turn.xy;
    output.size = plant.size;
    output.lean = plant.lean;
    let choice = wood_choose(wood_unturned(toward, plant.turn.xy));
    output.views = choice.views;
    // The smaller it is on the screen, the more of it is the nearest view alone.
    let rows = transpose(view.unjittered_view_proj);
    let tall = reach.y * length(rows[1].xyz) / max(length(away), 1e-3);
    let alone = pow(choice.shares, vec3(mix(9.0, 1.0, smoothstep(0.012, 0.05, tall))));
    output.shares = alone / (alone.x + alone.y + alone.z);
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
    return wood_met(at, ray, input.size, WoodChoice(input.views, input.shares), level);
}

// How much of a pixel must be plant for it to show. Where the texels are smaller than the pixels a
// noise stands for a crown's edge, which would else shrink with distance. It is another
// for each of the pictures that are laid over one another, whose mean is then as soft as the crown, and
// steady where there is only one.
fn wood_cut(pixel: vec2<f32>, level: f32) -> f32 {
    let soft = 0.42 * clamp(level, 0.0, 1.0);
    let moved = vec2(floor(5.588238 * f32(view.jitter_phase % 64u)));
    return 0.5 + (plant_dither(pixel + vec2(19.0, 7.0) + moved) - 0.5) * 2.0 * soft;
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
