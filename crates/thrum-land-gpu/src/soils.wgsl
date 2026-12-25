// What a soil looks like at a point, for the picture near by and for the painted pages far off.
struct GroundSoil {
    // The colour of a plain one, or what its pictures' colour is multiplied by; and its roughness.
    colour: vec4<f32>,
    // Repeats a metre, its first picture or less than zero for none, how much of it is metal, and how
    // much of the light of the grass on it is its flowers'.
    shape: vec4<f32>,
    // How it varies from place to place (`ground_vary`), how much its picture shows once more, larger,
    // and whether it lies on cliffs.
    varies: vec4<f32>,
    // The grass on it: its height in metres or zero for none, how thick it stands, how dry it is and
    // flowers a square metre; then its colour with how much of the ground it hides; and a flower's
    // with what the light of the soil's own picture is divided by.
    grows: vec4<f32>,
    leaf: vec4<f32>,
    petals: vec4<f32>,
}
@group(GROUND) @binding(3) var<storage, read> ground_soils: array<GroundSoil, 128>;
// Two pictures a soil: the colour's square root and the height, then the normal along x and z, the
// roughness and the occlusion. The first two say how all ground varies: earth's light, warmth and
// the tufts of a meadow and rock's light, then the steepness of earth's lumps and of rock's blocks.
@group(GROUND) @binding(4) var ground_pictures: texture_2d_array<f32>;
@group(GROUND) @binding(5) var ground_sampler: sampler;

const GROUND_STRAW: vec3<f32> = vec3<f32>(0.29, 0.225, 0.105);

struct GroundLook {
    colour: vec3<f32>,
    height: f32,
    // What the soil's own bumps take from the ground's normal.
    bends: vec3<f32>,
    roughness: f32,
    occlusion: f32,
    metal: f32,
    varies: f32,
    // How much of the ground grass hides, and its colour as many times over.
    grown: f32,
    leaf: vec3<f32>,
}

// The colour of all the grass on a soil together: green, straw and flowers.
fn ground_leaf(soil: GroundSoil) -> vec3<f32> {
    let grass = mix(soil.leaf.rgb, GROUND_STRAW, 0.8 * soil.grows.z);
    return mix(grass, soil.petals.rgb, soil.shape.w);
}

// How much of a slope grass can stand on.
fn ground_holds(normal: vec3<f32>) -> f32 { return smoothstep(0.62, 0.80, normal.y); }

// How thick grass stands where so much of the ground is of soils that grow it. It thins out before
// they end, so that nothing stands on what lies beside them.
fn ground_stands(share: f32) -> f32 { return smoothstep(0.30, 0.85, share); }

fn ground_hash(at: vec2<i32>) -> f32 {
    var m = (u32(at.x) * 198491317u) ^ (u32(at.y) * 6542989u) ^ 0x7FC0A871u;
    m = (m ^ (m >> 16u)) * 0x45D9F3Bu;
    m = m ^ (m >> 15u);
    return f32(m & 65535u) / 65535.0;
}

fn ground_blend(a: GroundLook, b: GroundLook, share: f32) -> GroundLook {
    return GroundLook(mix(a.colour, b.colour, share), mix(a.height, b.height, share),
        mix(a.bends, b.bends, share), mix(a.roughness, b.roughness, share),
        mix(a.occlusion, b.occlusion, share), mix(a.metal, b.metal, share),
        mix(a.varies, b.varies, share), a.grown, a.leaf);
}

// A point of the ground and what a pixel covers of it, in metres across the world.
struct GroundPlace {
    at: vec3<f32>,
    normal: vec3<f32>,
    dx: vec3<f32>,
    dy: vec3<f32>,
}

// The same, as one side of the world sees it.
struct GroundSide { at: vec2<f32>, dx: vec2<f32>, dy: vec2<f32> }

fn ground_top(place: GroundPlace) -> GroundSide {
    return GroundSide(place.at.xz, place.dx.xz, place.dy.xz);
}
fn ground_x_side(place: GroundPlace) -> GroundSide {
    return GroundSide(place.at.zy, place.dx.zy, place.dy.zy);
}
fn ground_z_side(place: GroundPlace) -> GroundSide {
    return GroundSide(place.at.xy, place.dx.xy, place.dy.xy);
}

// How much of a point each side of the world lays a picture on: x, the top and z. A picture laid
// from above alone is drawn out down a cliff.
fn ground_sides(normal: vec3<f32>) -> vec3<f32> {
    let near = pow(abs(normal), vec3(6.0));
    let share = max(near / (near.x + near.y + near.z) - 0.08, vec3(0.0));
    return share / (share.x + share.y + share.z);
}

// Heights that rise along one side's two ways, as what they take from the ground's normal.
fn ground_bends(rise: vec2<f32>, normal: vec3<f32>, side: u32) -> vec3<f32> {
    switch side {
        case 0u: { return vec3(0.0, rise.y, rise.x) * abs(normal.x); }
        case 1u: { return vec3(rise.x, 0.0, rise.y) * normal.y; }
        default: { return vec3(rise.x, rise.y, 0.0) * abs(normal.z); }
    }
}

struct GroundPicture {
    colour: vec3<f32>,
    height: f32,
    rise: vec2<f32>,
    roughness: f32,
    occlusion: f32,
}

fn ground_corner(at: vec2<f32>) -> vec2<f32> {
    let cell = vec2<i32>(at);
    return vec2(ground_hash(cell), ground_hash(cell + vec2(7919, 104729)));
}

// A soil's picture without end. It would repeat, so it is cut in lozenges, each from another part of
// it, and the highest of the up to three that meet at a point shows there.
fn ground_picture(layer: i32, uv: vec2<f32>, dx: vec2<f32>, dy: vec2<f32>) -> GroundPicture {
    let slanted = vec2(uv.x - uv.y * 0.57735027, uv.y * 1.1547005) * 1.43;
    let whole = floor(slanted);
    let part = slanted - whole;
    let over = part.x + part.y > 1.0;
    let corners = array<vec2<f32>, 3>(whole + select(vec2(0.0), vec2(1.0), over),
        whole + vec2(1.0, 0.0), whole + vec2(0.0, 1.0));
    var shares = select(vec3(1.0 - part.x - part.y, part),
        vec3(part.x + part.y - 1.0, 1.0 - part.yx), over);
    shares = pow(shares, vec3(5.0));
    shares = max(shares / (shares.x + shares.y + shares.z) - 0.04, vec3(0.0));
    var found = GroundPicture(vec3(0.0), 0.0, vec2(0.0), 0.0, 0.0);
    var total = 0.0;
    for (var corner = 0u; corner < 3u; corner++) {
        if shares[corner] <= 0.0 { continue; }
        let at = uv + ground_corner(corners[corner]);
        let first = textureSampleGrad(ground_pictures, ground_sampler, at, layer, dx, dy);
        let second = textureSampleGrad(ground_pictures, ground_sampler, at, layer + 1, dx, dy);
        let normal = second.xy * 2.0 - 1.0;
        let up = sqrt(max(1.0 - dot(normal, normal), 0.05));
        let share = shares[corner] * (0.12 + first.a * first.a);
        found.colour += first.rgb * first.rgb * share;
        found.height += first.a * share;
        found.rise -= normal / up * share;
        found.roughness += second.z * share;
        found.occlusion += second.w * share;
        total += share;
    }
    return GroundPicture(found.colour / total, found.height / total, found.rise / total,
        found.roughness / total, found.occlusion / total);
}

fn ground_laid(soil: GroundSoil, side: GroundSide) -> GroundPicture {
    let layer = i32(soil.shape.y);
    let uv = side.at * soil.shape.x;
    let dx = side.dx * soil.shape.x;
    let dy = side.dy * soil.shape.x;
    var found = ground_picture(layer, uv, dx, dy);
    found.colour *= soil.colour.rgb;
    if soil.varies.y > 0.0 {
        // The same splits and ledges nine times as large, which is what a cliff shows from afar.
        let large = ground_picture(layer, uv * 0.113 + 0.37, dx * 0.113, dy * 0.113);
        found.colour *= 1.0 + (large.height - 0.5) * 1.5 * soil.varies.y;
        found.rise += large.rise * 0.55 * soil.varies.y;
        found.occlusion *= mix(1.0, large.occlusion, 0.6 * soil.varies.y);
    }
    return found;
}

fn ground_soil(id: u32, place: GroundPlace) -> GroundLook {
    let soil = ground_soils[id];
    let grown = soil.leaf.a * ground_holds(place.normal);
    if soil.shape.y < 0.0 {
        return GroundLook(soil.colour.rgb, 0.5, vec3(0.0), soil.colour.a, 1.0, soil.shape.z,
            soil.varies.x, grown, ground_leaf(soil) * grown);
    }
    var shares = vec3(0.0, 1.0, 0.0);
    if soil.varies.z > 0.0 { shares = ground_sides(place.normal); }
    var found = GroundLook(vec3(0.0), 0.0, vec3(0.0), 0.0, 0.0, 0.0, soil.varies.x, grown,
        vec3(0.0));
    for (var side = 0u; side < 3u; side++) {
        let share = shares[side];
        if share <= 0.0 { continue; }
        var seen = ground_top(place);
        if side == 0u { seen = ground_x_side(place); }
        if side == 2u { seen = ground_z_side(place); }
        let laid = ground_laid(soil, seen);
        found.colour += laid.colour * share;
        found.height += laid.height * share;
        found.bends += ground_bends(laid.rise, place.normal, side) * share;
        found.roughness += laid.roughness * share;
        found.occlusion += laid.occlusion * share;
    }
    if grown > 0.0 {
        // The lights and darks of its own picture are those of the grass on it.
        let light = dot(found.colour, vec3(0.3, 0.6, 0.1)) * soil.petals.a;
        found.leaf = ground_leaf(soil) * grown * mix(1.0, clamp(light, 0.4, 1.7), 0.5);
        // What lies under dry grass is dry too.
        let straw = GROUND_STRAW * light * 0.8;
        found.colour = mix(found.colour, straw, 0.75 * soil.grows.z);
    }
    return found;
}

// The same, with what a pixel covers no more than three times as long as it is wide. Blotches seen
// along the ground would be combed into streaks.
fn ground_evened(place: GroundPlace) -> GroundPlace {
    let wide = length(place.dx);
    let deep = length(place.dy);
    let least = max(wide, deep) / 3.0;
    return GroundPlace(place.at, place.normal, place.dx * max(least / max(wide, 1e-6), 1.0),
        place.dy * max(least / max(deep, 1e-6), 1.0));
}

// What the colour is multiplied by, what lumps take from the normal, and how much of a tuft it is.
struct GroundVary { tint: vec3<f32>, bends: vec3<f32>, tufts: f32 }

// How the ground at a point differs from the ground beside it: one picture 97 m wide, laid over
// itself turned and a third as wide, so that neither shows where it repeats. `varies` is one number,
// so that it can be painted: nothing at 0, all that earth varies at 1/4 and all that rock does at 3/4.
// Of `grass` it shows the tufts, and is as green all over but for a little. Of rock that was
// `painted` from above, which leaves no detail on a cliff, it shows blocks once more, smaller. Along
// the ground less of it `shows`: what is dark lies low, behind what stands before it.
fn ground_vary(place: GroundPlace, varies: f32, grass: f32, painted: f32, shows: f32) -> GroundVary {
    let rock = saturate(varies * 2.0 - 0.5);
    let earth = min(varies * 4.0, 1.0) - rock;
    let shares = ground_sides(place.normal);
    let wide = 1.0 / 97.0;
    let close = 1.0 / 29.3;
    let turn = mat2x2<f32>(0.8290376, 0.5591929, -0.5591929, 0.8290376);
    var light = 1.0;
    var warm = 0.0;
    var tufts = 0.0;
    var bends = vec3(0.0);
    for (var side = 0u; side < 3u; side++) {
        let share = shares[side];
        if share <= 0.0 { continue; }
        var seen = ground_top(place);
        if side == 0u { seen = ground_x_side(place); }
        if side == 2u { seen = ground_z_side(place); }
        let at = turn * seen.at * close + 0.41;
        let dx = turn * seen.dx * close;
        let dy = turn * seen.dy * close;
        let first = textureSampleGrad(ground_pictures, ground_sampler, seen.at * wide, 0,
            seen.dx * wide, seen.dy * wide) - 0.5;
        let second = textureSampleGrad(ground_pictures, ground_sampler, at, 0, dx, dy) - 0.5;
        let rise = textureSampleGrad(ground_pictures, ground_sampler, seen.at * wide, 1,
            seen.dx * wide, seen.dy * wide) - 0.5;
        let rise_close = textureSampleGrad(ground_pictures, ground_sampler, at, 1, dx, dy) - 0.5;
        light += ((first.r + second.r) * 0.9 * earth + (first.a + second.a) * 0.85 * rock) * share;
        warm += (first.g + second.g * 0.5) * (earth + 0.4 * rock) * share;
        let lumps = rise.xy * 0.5 + (rise_close.xy * turn) * 0.7;
        var blocks = rise.zw * 1.1 + (rise_close.zw * turn) * 0.8;
        tufts += (first.b * 0.55 + second.b) * share;
        if rock * painted > 0.02 {
            let small = 1.0 / 8.9;
            let third = textureSampleGrad(ground_pictures, ground_sampler, seen.at * small, 0,
                seen.dx * small, seen.dy * small) - 0.5;
            let rise_small = textureSampleGrad(ground_pictures, ground_sampler, seen.at * small, 1,
                seen.dx * small, seen.dy * small) - 0.5;
            light += third.a * 0.8 * rock * painted * share;
            blocks += rise_small.zw * 0.8 * painted;
        }
        bends += ground_bends(lumps * earth + blocks * rock, place.normal, side) * share;
    }
    light = 1.0 + (max(light, 0.25) * (1.0 + 0.85 * tufts * grass) - 1.0) * shows;
    warm *= mix(0.34, 0.17, grass);
    return GroundVary(vec3(light * (1.0 + warm), light, light * (1.0 - warm)), bends, tufts);
}

// The soils that meet at a point: up to three, by how much there is of each, and their height maps
// say which shows, so stones stay clear of the mud between them.
fn ground_meet(ids: vec3<u32>, shares: vec3<f32>, place: GroundPlace) -> GroundLook {
    var most = ground_soil(ids.x, place);
    if shares.y <= 0.004 { return most; }
    // One of which there is hardly any lies in the deepest gaps alone.
    let second = ground_soil(ids.y, place);
    var third = second;
    var stands = vec3(shares.x + 0.6 * most.height,
        shares.y + 0.6 * min(second.height, shares.y * 8.0), -9.0);
    if shares.z > 0.004 {
        third = ground_soil(ids.z, place);
        stands.z = shares.z + 0.6 * min(third.height, shares.z * 8.0);
    }
    let least = max(stands.x, max(stands.y, stands.z)) - 0.2;
    var shows = max(stands - least, vec3(0.0));
    // What a pixel cannot tell apart it sees mixed, by how much there is of each.
    let far = saturate((min(length(place.dx), length(place.dy)) - 0.12) * 2.5);
    shows = mix(shows / (shows.x + shows.y + shows.z), shares / (shares.x + shares.y + shares.z), far);
    let green = vec3(most.grown, second.grown, third.grown) * shares / (shares.x + shares.y + shares.z);
    let grown = green.x + green.y + green.z;
    let leaf = most.leaf / max(most.grown, 1e-3) * green.x
        + second.leaf / max(second.grown, 1e-3) * green.y + third.leaf / max(third.grown, 1e-3) * green.z;
    most = ground_blend(most, second, shows.y / max(shows.x + shows.y, 1e-4));
    most = ground_blend(most, third, shows.z);
    most.grown = ground_stands(grown);
    most.leaf = leaf / max(grown, 1e-3) * most.grown;
    return most;
}
