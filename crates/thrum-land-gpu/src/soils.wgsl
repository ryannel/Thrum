// What a soil looks like at a point, for the picture near by and for the painted pages far off.
struct GroundSoil {
    // The colour of a plain one, or what its pictures' colour is multiplied by; and its roughness.
    colour: vec4<f32>,
    // Repeats a metre, its first picture or less than zero for none, and how much of it is metal.
    shape: vec4<f32>,
    // How unlike itself it is from place to place, and how much its picture shows once more, larger.
    varies: vec4<f32>,
}
@group(GROUND) @binding(3) var<uniform> ground_soils: array<GroundSoil, 128>;
// Two pictures a soil: the colour's square root and the height, then the normal along x and z, the
// roughness and the occlusion. The first two say how all ground varies: light, warmth and tussocks,
// then the steepness of its lumps.
@group(GROUND) @binding(4) var ground_pictures: texture_2d_array<f32>;
@group(GROUND) @binding(5) var ground_sampler: sampler;

struct GroundLook {
    colour: vec3<f32>,
    height: f32,
    // Metres risen over a metre along x and z, that the soil adds to the ground's own.
    rise: vec2<f32>,
    roughness: f32,
    occlusion: f32,
    metal: f32,
    varies: f32,
}

fn ground_hash(at: vec2<i32>) -> f32 {
    var m = (u32(at.x) * 198491317u) ^ (u32(at.y) * 6542989u) ^ 0x7FC0A871u;
    m = (m ^ (m >> 16u)) * 0x45D9F3Bu;
    m = m ^ (m >> 15u);
    return f32(m & 65535u) / 65535.0;
}

// Even noise from 0 to 1, one hill a metre of `at`.
fn ground_noise(at: vec2<f32>) -> f32 {
    let i = vec2<i32>(floor(at));
    let f = fract(at);
    let u = f * f * (3.0 - 2.0 * f);
    return mix(mix(ground_hash(i), ground_hash(i + vec2(1, 0)), u.x),
        mix(ground_hash(i + vec2(0, 1)), ground_hash(i + vec2(1, 1)), u.x), u.y);
}

fn ground_blend(a: GroundLook, b: GroundLook, share: f32) -> GroundLook {
    return GroundLook(mix(a.colour, b.colour, share), mix(a.height, b.height, share),
        mix(a.rise, b.rise, share), mix(a.roughness, b.roughness, share),
        mix(a.occlusion, b.occlusion, share), mix(a.metal, b.metal, share),
        mix(a.varies, b.varies, share));
}

fn ground_picture(soil: GroundSoil, uv: vec2<f32>, dx: vec2<f32>, dy: vec2<f32>) -> GroundLook {
    let layer = i32(soil.shape.y);
    let first = textureSampleGrad(ground_pictures, ground_sampler, uv, layer, dx, dy);
    let second = textureSampleGrad(ground_pictures, ground_sampler, uv, layer + 1, dx, dy);
    let normal = second.xy * 2.0 - 1.0;
    let up = sqrt(max(1.0 - dot(normal, normal), 0.05));
    return GroundLook(first.rgb * first.rgb * soil.colour.rgb, first.a, -normal / up, second.z,
        second.w, 0.0, soil.varies.x);
}

// One soil at a point `at` metres across the world, and the footprint of a pixel there. A picture
// repeats, so it is laid twice, each time moved by another step of a slow noise, and the higher of
// the two shows where they meet.
fn ground_soil(id: u32, at: vec2<f32>, dx: vec2<f32>, dy: vec2<f32>) -> GroundLook {
    let soil = ground_soils[id];
    if soil.shape.y < 0.0 {
        return GroundLook(soil.colour.rgb, 0.5, vec2(0.0), soil.colour.a, 1.0, soil.shape.z,
            soil.varies.x);
    }
    let uv = at * soil.shape.x;
    let across = dx * soil.shape.x;
    let down = dy * soil.shape.x;
    let step = ground_noise(uv * 0.31 + vec2(f32(id) * 7.3, 0.0)) * 7.0;
    let here = floor(step);
    let turn = vec2(0.7548777, 0.5698403);
    let share = step - here;
    var look = ground_picture(soil, uv + fract(here * turn), across, down);
    if share >= 0.15 {
        let second = ground_picture(soil, uv + fract((here + 1.0) * turn), across, down);
        let shows = smoothstep(0.4, 0.6, share + (second.height - look.height) * 0.25);
        look = ground_blend(look, second, shows);
    }
    if soil.varies.y > 0.0 {
        // The same splits and ledges nine times as large, which is what a cliff shows from afar.
        let large = ground_picture(soil, vec2(uv.y, -uv.x) * 0.113 + 0.37, vec2(across.y, -across.x) * 0.113,
            vec2(down.y, -down.x) * 0.113);
        look.colour *= 1.0 + (large.height - 0.5) * 1.5 * soil.varies.y;
        look.rise += vec2(-large.rise.y, large.rise.x) * 0.55 * soil.varies.y;
        look.occlusion *= mix(1.0, large.occlusion, 0.6 * soil.varies.y);
    }
    return look;
}

struct GroundVary { light: f32, warm: f32, rise: vec2<f32> }

// How the ground at a point differs from the ground beside it: one picture 97 m wide, laid over
// itself turned and a third as wide, so that neither shows where it repeats.
fn ground_vary(at: vec2<f32>, dx: vec2<f32>, dy: vec2<f32>) -> GroundVary {
    let wide = 1.0 / 97.0;
    let close = 1.0 / 29.3;
    let c = 0.8290376;
    let s = 0.5591929;
    let turn = mat2x2<f32>(c, s, -s, c);
    let at_close = turn * at * close + 0.41;
    let dx_close = turn * dx * close;
    let dy_close = turn * dy * close;
    let first = textureSampleGrad(ground_pictures, ground_sampler, at * wide, 0, dx * wide, dy * wide);
    let second = textureSampleGrad(ground_pictures, ground_sampler, at_close, 0, dx_close, dy_close);
    let rise = textureSampleGrad(ground_pictures, ground_sampler, at * wide, 1, dx * wide, dy * wide).xy - 0.5;
    let rise_close = textureSampleGrad(ground_pictures, ground_sampler, at_close, 1, dx_close, dy_close).xy - 0.5;
    return GroundVary((first.r - 0.5) * 0.9 + (second.r - 0.5) * 0.9, (first.g - 0.5) + (second.g - 0.5) * 0.5,
        rise * 0.5 + (rise_close * turn) * 0.7);
}

// The colour a soil has where the ground varies so.
fn ground_tint(vary: GroundVary, varies: f32) -> vec3<f32> {
    let light = max(1.0 + vary.light * varies, 0.25);
    let warm = vary.warm * 0.34 * varies;
    return vec3(light * (1.0 + warm), light, light * (1.0 - warm));
}

// The soils that meet at a point: up to three, by how much there is of each, and their height maps
// say which shows, so stones stay clear of the mud between them.
fn ground_meet(ids: vec3<u32>, shares: vec3<f32>, at: vec2<f32>, dx: vec2<f32>, dy: vec2<f32>) -> GroundLook {
    var most = ground_soil(ids.x, at, dx, dy);
    if shares.y <= 0.004 { return most; }
    // One of which there is hardly any lies in the deepest gaps alone.
    let second = ground_soil(ids.y, at, dx, dy);
    var third = second;
    var stands = vec3(shares.x + 0.6 * most.height,
        shares.y + 0.6 * min(second.height, shares.y * 8.0), -9.0);
    if shares.z > 0.004 {
        third = ground_soil(ids.z, at, dx, dy);
        stands.z = shares.z + 0.6 * min(third.height, shares.z * 8.0);
    }
    let least = max(stands.x, max(stands.y, stands.z)) - 0.2;
    var shows = max(stands - least, vec3(0.0));
    // What a pixel cannot tell apart it sees mixed, by how much there is of each.
    let far = saturate((min(length(dx), length(dy)) - 0.12) * 2.5);
    shows = mix(shows / (shows.x + shows.y + shows.z), shares / (shares.x + shares.y + shares.z), far);
    most = ground_blend(most, second, shows.y / max(shows.x + shows.y, 1e-4));
    return ground_blend(most, third, shows.z);
}
