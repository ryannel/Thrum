// A plant as its views show it, after bend.wgsl, views.wgsl and what declares `base_textures`,
// `normal_textures` and `material_sampler`. The first holds the square root of the colour and how much
// of a texel is plant. The second holds which way its surface faces across and up the view, how near
// the eye it is, and how much of it is leaf. All of either is multiplied by the plant's share.

struct WoodChoice {
    views: vec3<u32>,
    shares: vec3<f32>,
}

// The three views round a direction, and how much of each to show.
fn wood_choose(toward: vec3<f32>) -> WoodChoice {
    let place = wood_view_place(toward);
    let cell = min(floor(place), vec2(WOOD_VIEWS - 2.0));
    let part = place - cell;
    let side = u32(WOOD_VIEWS);
    let first = u32(cell.y) * side + u32(cell.x);
    if part.x + part.y < 1.0 {
        return WoodChoice(vec3(first, first + 1u, first + side),
            vec3(1.0 - part.x - part.y, part.x, part.y));
    }
    return WoodChoice(vec3(first + side + 1u, first + side, first + 1u),
        vec3(part.x + part.y - 1.0, 1.0 - part.x, 1.0 - part.y));
}

// The one view that is nearest to a direction, for what nobody looks at closely.
fn wood_choose_one(toward: vec3<f32>) -> WoodChoice {
    let cell = floor(wood_view_place(toward) + 0.5);
    let view = u32(cell.y) * u32(WOOD_VIEWS) + u32(cell.x);
    return WoodChoice(vec3(view), vec3(1.0, 0.0, 0.0));
}

struct WoodSeen {
    colour: vec3<f32>,
    cover: f32,
    normal: vec3<f32>,
    leaf: f32,
    at: vec3<f32>,
    level: f32,
}

// What a ray of light through a point meets, all on the plant itself before it is turned and scaled.
fn wood_met(at: vec3<f32>, along: vec3<f32>, size: vec4<f32>, choice: WoodChoice, level: f32) -> WoodSeen {
    let middle = wood_middle(size);
    let side = u32(WOOD_VIEWS);
    var seen: WoodSeen;
    seen.level = level;
    for (var index = 0u; index < 3u; index++) {
        let share = choice.shares[index];
        if share < 0.004 { continue; }
        let layer = choice.views[index];
        let one = wood_view(vec2(f32(layer % side), f32(layer / side)));
        let reach = wood_reach(size, one.toward);
        let facing = dot(along, one.toward);
        if abs(facing) < 1e-3 { continue; }
        // Where the ray passes the middle of this view, and then the depth that it shows there.
        var deep = 0.0;
        var place = vec2(0.0);
        var shown = vec4(0.0);
        for (var step = 0u; step < 2u; step++) {
            let point = at + along * (dot(middle + one.toward * deep - at, one.toward) / facing) - middle;
            place = vec2(dot(point, one.right) / reach.x, dot(point, one.up) / reach.y);
            let uv = place * vec2(0.5, -0.5) + 0.5;
            shown = textureSampleLevel(normal_textures, material_sampler, uv, i32(layer), level);
            if step == 0u {
                let kept = textureSampleLevel(base_textures, material_sampler, uv, i32(layer), level).a;
                if kept < 0.02 { continue; }
                deep = (shown.z / kept * 2.0 - 1.0) * reach.z;
            }
        }
        if any(abs(place) > vec2(1.0)) { continue; }
        let uv = place * vec2(0.5, -0.5) + 0.5;
        let colour = textureSampleLevel(base_textures, material_sampler, uv, i32(layer), level);
        if colour.a < 0.02 { continue; }
        let tilt = clamp(shown.xy / colour.a * 2.0 - 1.0, vec2(-1.0), vec2(1.0));
        let out = sqrt(max(1.0 - dot(tilt, tilt), 0.0));
        let depth = (shown.z / colour.a * 2.0 - 1.0) * reach.z;
        seen.colour += colour.rgb * share;
        seen.cover += colour.a * share;
        seen.leaf += shown.w * share;
        seen.normal += (one.right * tilt.x + one.up * tilt.y + one.toward * out) * (colour.a * share);
        seen.at += (middle + one.right * place.x * reach.x + one.up * place.y * reach.y
            + one.toward * depth) * (colour.a * share);
    }
    if seen.cover > 0.0 {
        let encoded = seen.colour / seen.cover;
        seen.colour = encoded * encoded;
        seen.leaf /= seen.cover;
        seen.at /= seen.cover;
        seen.normal = normalize(seen.normal + vec3(0.0, 1e-4, 0.0));
    }
    return seen;
}

// The step of the pictures whose texels are as large as so many metres on the plant.
fn wood_level(metres: f32, size: vec4<f32>, toward: vec3<f32>) -> f32 {
    let reach = wood_reach(size, toward);
    return max(log2(metres * WOOD_TEXELS / (2.0 * sqrt(reach.x * reach.y))), 0.0);
}
