// The card of a plant in a map of the Sun, after bend.wgsl, views.wgsl and card.wgsl. It is as near the
// Sun as the leaves that it shows, so a crown shades itself.
@group(0) @binding(0) var<uniform> light_view_projection: mat4x4<f32>;
@group(1) @binding(1) var base_textures: texture_2d_array<f32>;
@group(1) @binding(2) var normal_textures: texture_2d_array<f32>;
@group(1) @binding(5) var material_sampler: sampler;

struct WoodCastCard {
    @builtin(position) position: vec4<f32>,
    // On the plant itself, before it is turned and scaled.
    @location(0) at: vec3<f32>,
    @location(1) @interpolate(flat) sun: vec3<f32>,
    @location(2) @interpolate(flat) size: vec4<f32>,
    @location(3) @interpolate(flat) views: vec3<u32>,
    @location(4) @interpolate(flat) shares: vec3<f32>,
    // How much farther along the map's depth a metre towards the Sun is.
    @location(5) @interpolate(flat) nearer: f32,
}

@vertex fn wood_card_caster(@builtin(vertex_index) index: u32, plant: WoodPlant) -> WoodCastCard {
    var corners = array<vec2<f32>, 6>(vec2(-1.0, 0.0), vec2(1.0, 0.0), vec2(1.0, 1.0),
        vec2(-1.0, 0.0), vec2(1.0, 1.0), vec2(-1.0, 1.0));
    let corner = corners[index % 6u];
    let up_view = (f32(index / 6u) + corner.y) / 2.0 - 1.0;
    let rows = transpose(light_view_projection);
    let sun = normalize(cross(normalize(rows[0].xyz), normalize(rows[1].xyz)));
    let across = vec3(sun.z, 0.0, -sun.x);
    let long = length(across);
    let side = select(vec3(1.0, 0.0, 0.0), across / long, long > 1e-4);
    let up = cross(sun, side);
    let scale = plant.place.w;
    let half = 0.5 * (plant.size.x - plant.size.z);
    let reach = 1.02 * vec2(plant.size.y,
        half * abs(up.y) + plant.size.y * abs(sun.y)) * scale;
    let still = wood_middle(plant.size) * scale + side * corner.x * reach.x + up * up_view * reach.y;
    let world = plant.place.xyz + still
        + wood_leans(still.y, plant.size.x * scale, plant.lean.xy);
    var output: WoodCastCard;
    output.position = light_view_projection * vec4(world, 1.0);
    output.at = wood_unturned(still, plant.turn.xy) / scale;
    output.sun = wood_unturned(sun, plant.turn.xy);
    output.size = plant.size;
    let choice = wood_choose_one(output.sun);
    output.views = choice.views;
    output.shares = choice.shares;
    output.nearer = dot(rows[2].xyz, sun) * scale;
    return output;
}

struct WoodCast {
    @builtin(frag_depth) depth: f32,
}

@fragment fn wood_card_cast(input: WoodCastCard) -> WoodCast {
    let metres = max(length(dpdx(input.at)), length(dpdy(input.at)));
    let level = wood_level(metres, input.size, input.sun);
    let seen = wood_met(base_textures, normal_textures, material_sampler, input.at, -input.sun, input.size,
        WoodChoice(input.views, input.shares), level);
    if seen.cover < 0.5 { discard; }
    // The depth of a picture is in steps, and two views of a leaf agree to some centimetres.
    let behind = 0.02 * length(input.size.xy) + metres;
    let toward = dot(seen.at - input.at, input.sun) - behind;
    return WoodCast(clamp(input.position.z + toward * input.nearer, 0.0, 1.0));
}
