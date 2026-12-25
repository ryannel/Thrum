// The soils that Thrum makes itself, as a 2.5 m square of each that meets its own other side.
// First come the height and the colour, then the normal and the occlusion from those heights.
struct MadeSoil { kind: u32, layer: u32, a: u32, b: u32 }
@group(0) @binding(0) var<uniform> made: MadeSoil;
@group(0) @binding(1) var pictures: texture_storage_2d_array<rgba8unorm, write>;
@group(0) @binding(2) var<storage, read_write> heights: array<vec2<f32>>;

const SIDE: u32 = 1024u;
const METRES: f32 = 2.5;

fn hash(at: vec2<i32>, seed: u32) -> u32 {
    var m = (u32(at.x) * 198491317u) ^ (u32(at.y) * 6542989u) ^ (seed * 0x9E3779B1u + 0x7FC0A871u);
    m = (m ^ (m >> 16u)) * 0x45D9F3Bu;
    m = (m ^ (m >> 16u)) * 0x45D9F3Bu;
    return m ^ (m >> 16u);
}
fn unit(value: u32) -> f32 { return f32(value & 65535u) / 65535.0; }
fn pair(at: vec2<i32>, seed: u32) -> vec2<f32> {
    let value = hash(at, seed);
    return vec2(unit(value), unit(value >> 16u));
}
fn round_to(at: vec2<i32>, count: i32) -> vec2<i32> { return ((at % count) + count) % count; }

// Smooth noise from -1 to 1 with `count` hills across the square.
fn noise(uv: vec2<f32>, count: i32, seed: u32) -> f32 {
    let at = uv * f32(count);
    let i = vec2<i32>(floor(at));
    let f = fract(at);
    let u = f * f * f * (f * (f * 6.0 - 15.0) + 10.0);
    var corner: array<f32, 4>;
    for (var index = 0; index < 4; index++) {
        let step = vec2(index & 1, index >> 1);
        let turn = unit(hash(round_to(i + step, count), seed)) * 6.2831853;
        corner[index] = dot(vec2(cos(turn), sin(turn)), f - vec2<f32>(step));
    }
    return 1.5 * mix(mix(corner[0], corner[1], u.x), mix(corner[2], corner[3], u.x), u.y);
}
fn fbm(uv: vec2<f32>, count: i32, octaves: i32, gain: f32, seed: u32) -> f32 {
    var sum = 0.0;
    var high = 1.0;
    var whole = 0.0;
    var across = count;
    for (var octave = 0; octave < octaves; octave++) {
        sum += high * noise(uv, across, seed + u32(octave) * 17u);
        whole += high;
        high *= gain;
        across *= 2;
    }
    return sum / whole;
}

struct Stone {
    // To the middle of the nearest stone and to the next one's, in stones.
    near: f32,
    next: f32,
    id: u32,
    away: vec2<f32>,
}
// Stones scattered `count` across the square, none on a grid.
fn stones(uv: vec2<f32>, count: i32, seed: u32) -> Stone {
    let at = uv * f32(count);
    let i = vec2<i32>(floor(at));
    var found = Stone(9.0, 9.0, 0u, vec2(0.0));
    for (var z = -1; z <= 1; z++) {
        for (var x = -1; x <= 1; x++) {
            let cell = i + vec2(x, z);
            let known = round_to(cell, count);
            let away = at - vec2<f32>(cell) - 0.1 - 0.8 * pair(known, seed);
            let far = length(away);
            if far < found.near {
                found = Stone(far, found.near, hash(known, seed + 5u), away);
            } else if far < found.next {
                found.next = far;
            }
        }
    }
    return found;
}

struct Made { height: f32, colour: vec3<f32>, rough: f32 }

// Heights are in metres. Colours are what light a surface gives back, not what a screen shows.
fn grass(uv: vec2<f32>) -> Made {
    // Earth and dead stalks under it.
    let earth = fbm(uv, 24, 4, 0.55, 3u);
    var out = Made(0.004 * earth, mix(vec3(0.050, 0.036, 0.022), vec3(0.12, 0.09, 0.05),
        saturate(0.5 + earth)), 0.95);
    let clump = fbm(uv, 5, 3, 0.5, 91u);
    // Blades lie over one another, each layer in finer cells and higher.
    for (var layer = 0u; layer < 5u; layer++) {
        let count = 34 + i32(layer) * 9;
        let size = METRES / f32(count);
        let at = uv * f32(count);
        let i = vec2<i32>(floor(at));
        for (var index = 0; index < 25; index++) {
            let cell = i + vec2(index % 5, index / 5) - 2;
            let known = round_to(cell, count);
            let seed = 100u + layer * 7u;
            let place = pair(known, seed);
            let shape = pair(known, seed + 1u);
            let tone = pair(known, seed + 2u);
            let root = vec2<f32>(cell) + place;
            let bend = noise(root / f32(count), 7, 55u) * 1.9;
            let turn = shape.x * 6.2831853 + bend;
            let along = vec2(cos(turn), sin(turn));
            let long = mix(0.05, 0.125, shape.y) / size;
            let away = at - root;
            let t = dot(away, along) / long;
            if t < 0.0 || t > 1.0 { continue; }
            // It bends over toward its tip.
            let curve = (tone.x - 0.5) * 0.9 * t * t * long * 0.5;
            let side = dot(away, vec2(-along.y, along.x)) - curve;
            let wide = mix(0.0022, 0.0040, tone.y) / size * (1.0 - t * t * 0.9);
            let edge = abs(side) / wide;
            if edge > 1.0 { continue; }
            let height = 0.012 + 0.010 * f32(layer) * (0.7 + 0.5 * clump)
                + 0.034 * sin(t * 2.4) * (0.6 + 0.5 * shape.y) - 0.002 * edge * edge;
            if height <= out.height { continue; }
            let dry = saturate(tone.x * 1.5 - 0.85 - clump * 0.7);
            let green = mix(vec3(0.055, 0.093, 0.018), vec3(0.135, 0.175, 0.045), tone.y);
            let straw = mix(vec3(0.27, 0.215, 0.10), vec3(0.17, 0.13, 0.06), shape.x);
            let vein = 1.0 - 0.22 * smoothstep(0.35, 0.0, edge);
            out = Made(height, mix(green, straw, dry) * vein * (0.62 + 0.5 * t), 0.72);
        }
    }
    return out;
}

fn rock(uv: vec2<f32>) -> Made {
    let bent = uv + 0.035 * vec2(fbm(uv, 4, 4, 0.5, 11u), fbm(uv, 4, 4, 0.5, 23u));
    let large = fbm(bent, 3, 6, 0.52, 31u);
    let small = fbm(uv, 32, 5, 0.6, 41u);
    // Beds that weather back at different speeds.
    let bed = fbm(vec2(bent.x, bent.y), 6, 3, 0.45, 47u) + large * 0.7;
    let steps = bed * 5.0;
    let ledge = (floor(steps) + smoothstep(0.55, 0.98, fract(steps))) / 5.0;
    // Splits run between blocks of two sizes, and close here and there.
    let blocks = stones(bent, 5, 61u);
    let chips = stones(bent + 0.01 * small, 13, 71u);
    let open = smoothstep(0.25, -0.2, fbm(uv, 5, 2, 0.5, 77u));
    let split = (1.0 - smoothstep(0.0, 0.055, blocks.next - blocks.near)) * open;
    let crack = (1.0 - smoothstep(0.0, 0.05, chips.next - chips.near)) * open * 0.55;
    let block = (unit(blocks.id) - 0.5) * 0.045;
    let height = 0.055 * ledge + 0.030 * large + 0.010 * small + block - 0.050 * split - 0.014 * crack;
    let worn = saturate(0.5 + ledge * 0.55 + small * 0.55);
    var colour = mix(vec3(0.120, 0.112, 0.100), vec3(0.300, 0.288, 0.262), worn);
    colour *= 0.86 + 0.28 * unit(blocks.id >> 8u);
    let rust = smoothstep(0.12, 0.5, fbm(uv, 7, 4, 0.55, 83u));
    colour = mix(colour, colour * vec3(1.18, 0.95, 0.72), rust * 0.6);
    let lichen = smoothstep(0.30, 0.42, fbm(uv, 11, 5, 0.62, 97u) + 0.25 * large);
    colour = mix(colour, vec3(0.30, 0.305, 0.215), lichen * 0.55);
    colour *= 1.0 - 0.6 * max(split, crack);
    return Made(height, colour, 0.82 - 0.10 * worn);
}

fn mud(uv: vec2<f32>) -> Made {
    let large = fbm(uv, 3, 4, 0.5, 131u);
    let small = fbm(uv, 28, 4, 0.55, 137u);
    // Trodden and rained on: folds pushed up beside the hollows that feet and wheels left.
    let bent = uv + 0.03 * vec2(fbm(uv, 5, 3, 0.5, 133u), fbm(uv, 5, 3, 0.5, 135u));
    let folds = 1.0 - abs(fbm(bent, 7, 4, 0.55, 139u)) * 2.6;
    let prints = smoothstep(0.05, 0.4, fbm(bent, 12, 2, 0.5, 141u));
    var height = 0.017 * large + 0.010 * folds - 0.010 * prints + 0.0035 * small;
    let level = -0.0035;
    let wet = 1.0 - smoothstep(level - 0.002, level + 0.008, height);
    height = max(height, level + 0.0005 * small);
    var colour = mix(vec3(0.098, 0.068, 0.044), vec3(0.168, 0.124, 0.084),
        saturate(0.42 + 0.7 * small + 16.0 * height));
    colour *= mix(1.0, 0.50, wet);
    var rough = mix(0.86, 0.30, wet);
    // Stones pressed into it, more in some places than in others.
    let many = smoothstep(-0.1, 0.5, fbm(uv, 4, 2, 0.5, 147u));
    for (var layer = 0u; layer < 2u; layer++) {
        let count = 26 + i32(layer) * 27;
        let stone = stones(uv, count, 149u + layer * 7u);
        let size = mix(0.14, 0.42, unit(stone.id >> 4u) * unit(stone.id >> 4u));
        if unit(stone.id >> 12u) > 0.08 + 0.34 * many || stone.near > size * 1.3 { continue; }
        let turn = unit(stone.id) * 6.2831853;
        let along = vec2(cos(turn), sin(turn));
        let far = length(vec2(dot(stone.away, along) * 0.8,
            dot(stone.away, vec2(-along.y, along.x)) * 1.2)) / size;
        if far >= 1.0 { continue; }
        let top = height + METRES / f32(count) * size * (0.62 * sqrt(1.0 - far * far) - 0.22);
        if top > height {
            height = top;
            let tone = unit(stone.id >> 9u);
            colour = mix(vec3(0.115, 0.100, 0.082), vec3(0.235, 0.215, 0.185), tone) * (0.9 + 0.3 * small);
            rough = 0.72;
        }
    }
    return Made(height, colour, rough);
}

fn snow(uv: vec2<f32>) -> Made {
    let large = fbm(uv, 3, 4, 0.45, 151u);
    // The wind leaves low ridges across its way.
    let bent = vec2(uv.x, uv.y + 0.05 * noise(uv, 4, 157u));
    let ridge = noise(vec2(bent.x, bent.y * 3.0), 5, 163u) * 0.6 + noise(vec2(bent.x, bent.y * 3.0), 10, 167u) * 0.4;
    let grain = fbm(uv, 90, 3, 0.7, 173u);
    let height = 0.016 * large + 0.011 * smoothstep(-0.5, 0.7, ridge) + 0.0011 * grain;
    let packed = saturate(0.5 + 0.9 * ridge);
    let colour = mix(vec3(0.70, 0.755, 0.82), vec3(0.86, 0.875, 0.89), packed) * (0.985 + 0.03 * grain);
    return Made(height, colour, 0.66 - 0.10 * packed);
}

fn sand(uv: vec2<f32>) -> Made {
    let bent = 0.022 * fbm(uv, 4, 3, 0.5, 181u) + 0.006 * noise(uv, 15, 191u);
    let wave = fract((uv.y + bent) * 22.0);
    // A ripple rises slowly on the windward side and drops on the other.
    let ripple = select((1.0 - wave) / 0.3, wave / 0.7, wave < 0.7);
    let fade = 0.55 + 0.45 * smoothstep(-0.4, 0.3, fbm(uv, 5, 2, 0.5, 193u));
    let grain = fbm(uv, 128, 3, 0.8, 197u);
    let height = 0.0095 * smoothstep(0.0, 1.0, ripple) * fade + 0.008 * fbm(uv, 3, 3, 0.5, 199u) + 0.0007 * grain;
    var colour = mix(vec3(0.33, 0.24, 0.145), vec3(0.48, 0.37, 0.24), 0.3 + 0.55 * ripple * fade);
    colour *= 0.94 + 0.16 * grain;
    return Made(height, colour, 0.92);
}

fn gravel(uv: vec2<f32>) -> Made {
    let dust = fbm(uv, 40, 4, 0.6, 211u);
    var out = Made(0.003 * dust, vec3(0.135, 0.12, 0.10) * (0.85 + 0.4 * dust), 0.95);
    for (var layer = 0u; layer < 4u; layer++) {
        let count = 88 - i32(layer) * 20;
        let stone = stones(uv, count, 223u + layer * 13u);
        let size = mix(0.30, 0.62, unit(stone.id >> 3u)) * (0.9 - 0.08 * f32(layer));
        if layer > 0u && (stone.id & 7u) > 4u { continue; }
        // Broken, so with corners: flats cut from a round one.
        let turn = unit(stone.id) * 6.2831853;
        let cut = vec2(cos(turn), sin(turn));
        let shape = max(length(stone.away * vec2(1.0, 1.25)),
            max(abs(dot(stone.away, cut)) * 1.22, abs(dot(stone.away, vec2(-cut.y, cut.x))) * 1.05));
        if shape > size { continue; }
        let inside = 1.0 - shape / size;
        let metres = METRES / f32(count);
        let height = out.height * 0.4 + metres * size * (0.85 * pow(inside, 0.42)
            + 0.3 * dot(stone.away, cut)) + 0.0006 * dust;
        if height < out.height { continue; }
        let tone = unit(stone.id >> 11u);
        var colour = mix(vec3(0.13, 0.125, 0.12), vec3(0.37, 0.355, 0.33), tone * tone);
        colour = mix(colour, vec3(0.27, 0.205, 0.15), step(0.8, unit(stone.id >> 7u)) * 0.7);
        out = Made(height, colour * (0.9 + 0.22 * dust), 0.78);
    }
    return out;
}

// What makes no hundred metres of ground alike, as a square that is laid some 97 m wide and again
// some 29. Earth is lighter and darker, drier and greener, with the lumps that go with it.
const VARIES: u32 = 6u;
fn varies(uv: vec2<f32>) -> Made {
    let bent = uv + 0.02 * vec2(fbm(uv, 5, 4, 0.6, 301u), fbm(uv, 5, 4, 0.6, 311u));
    // Each size of blotch is as strong as the last, as in any picture of the outdoors.
    let light = fbm(bent, 4, 8, 0.92, 321u) * 1.25;
    // Tussocks and bare spots have an edge where most of ground has none.
    let spots = smoothstep(0.10, 0.34, fbm(bent, 24, 5, 0.66, 331u));
    let warm = fbm(bent, 3, 6, 0.62, 341u);
    let lies = light * 1.5 - 0.34 * spots;
    return Made(lies, vec3(saturate(0.5 + 0.5 * lies), saturate(0.5 + warm), tufts(bent)), 0.0);
}

// How a meadow looks from above: tufts lit on their crowns, each as light as it likes, and dark
// between them. Its mean is a half.
fn tufts(uv: vec2<f32>) -> f32 {
    let bent = uv + 0.004 * vec2(noise(uv, 90, 401u), noise(uv, 90, 411u));
    var light = 0.5;
    for (var size = 0u; size < 2u; size++) {
        let tuft = stones(bent, 27 + 36 * i32(size), 421u + size * 7u);
        let crown = 1.0 - smoothstep(0.05, 0.90, tuft.near);
        light += (crown * (0.6 + 0.4 * unit(tuft.id >> 4u)) - 0.466) * 0.5;
    }
    return saturate(light + 0.34 * fbm(uv, 110, 4, 0.8, 441u));
}

// Rock breaks into leaning blocks of every size instead, with a dark split between two.
fn crags(uv: vec2<f32>) -> vec2<f32> {
    let bent = uv + 0.016 * vec2(fbm(uv, 7, 5, 0.6, 351u), fbm(uv, 7, 5, 0.6, 361u));
    var height = 0.0;
    var light = fbm(bent, 6, 7, 0.9, 371u) * 0.55;
    var count = 7;
    for (var size = 0u; size < 4u; size++) {
        let block = stones(bent, count, 381u + size * 13u);
        let turn = unit(block.id) * 6.2831853;
        let split = 1.0 - smoothstep(0.0, 0.10, block.next - block.near);
        let shut = smoothstep(-0.25, 0.3, fbm(uv, count, 2, 0.5, 383u + size * 13u));
        height += (dot(block.away, vec2(cos(turn), sin(turn))) * 1.1 - 0.35 * split * shut) / f32(count);
        light += (unit(block.id >> 9u) - 0.5) * 0.34 - split * shut * 0.42;
        count = count * 5 / 2 + 1;
    }
    return vec2(height, light + 0.12);
}

fn soil(uv: vec2<f32>) -> Made {
    switch made.kind {
        case 0u: { return grass(uv); }
        case 1u: { return rock(uv); }
        case 2u: { return mud(uv); }
        case 3u: { return snow(uv); }
        case 4u: { return sand(uv); }
        case 5u: { return gravel(uv); }
        default: { return varies(uv); }
    }
}

// How high its height map goes, in metres.
fn reach() -> f32 {
    return array<f32, 6>(0.11, 0.20, 0.060, 0.050, 0.040, 0.060)[min(made.kind, 5u)];
}

fn spot(at: vec2<i32>) -> u32 {
    let place = (at + vec2(i32(SIDE))) % vec2(i32(SIDE));
    return u32(place.y) * SIDE + u32(place.x);
}

@compute @workgroup_size(8, 8) fn raise(@builtin(global_invocation_id) id: vec3<u32>) {
    let found = soil((vec2<f32>(id.xy) + 0.5) / f32(SIDE));
    heights[id.y * SIDE + id.x] = vec2(found.height, found.rough);
    if made.kind == VARIES {
        let rocky = crags((vec2<f32>(id.xy) + 0.5) / f32(SIDE));
        heights[id.y * SIDE + id.x].y = rocky.x;
        textureStore(pictures, id.xy, made.layer, vec4(found.colour, saturate(0.5 + 0.5 * rocky.y)));
        return;
    }
    let height = saturate(0.5 + (found.height - 0.32 * reach()) / reach());
    textureStore(pictures, id.xy, made.layer, vec4(sqrt(saturate(found.colour)), height));
}

@compute @workgroup_size(8, 8) fn light(@builtin(global_invocation_id) id: vec3<u32>) {
    let at = vec2<i32>(id.xy);
    let here = heights[spot(at)];
    if made.kind == VARIES {
        // Steepness by itself: whoever lays it says how high its lumps are.
        let rise = mat2x2(heights[spot(at + vec2(1, 0))] - heights[spot(at - vec2(1, 0))],
            heights[spot(at + vec2(0, 1))] - heights[spot(at - vec2(0, 1))]);
        let lumps = vec2(rise[0].x, rise[1].x) * 1.6;
        let blocks = vec2(rise[0].y, rise[1].y) * f32(SIDE) * 0.5;
        textureStore(pictures, id.xy, made.layer + 1u,
            vec4(saturate(lumps + 0.5), blocks / (1.0 + abs(blocks)) * 0.5 + 0.5));
        return;
    }
    let step = METRES / f32(SIDE);
    let rise = vec2(heights[spot(at + vec2(1, 0))].x - heights[spot(at - vec2(1, 0))].x,
        heights[spot(at + vec2(0, 1))].x - heights[spot(at - vec2(0, 1))].x) / (2.0 * step);
    // The sky a point still sees over what stands round it.
    var hidden = 0.0;
    for (var way = 0u; way < 12u; way++) {
        let turn = (f32(way) + 0.5) * 0.52359878;
        let along = vec2(cos(turn), sin(turn));
        var steepest = 0.0;
        for (var ring = 1u; ring <= 6u; ring++) {
            let far = f32(ring * ring) * 1.3 + 1.0;
            let other = heights[spot(at + vec2<i32>(round(along * far)))].x;
            steepest = max(steepest, (other - here.x) / (far * step));
        }
        hidden += steepest / sqrt(1.0 + steepest * steepest);
    }
    let open = saturate(1.0 - hidden / 12.0);
    let normal = normalize(vec3(-rise.x, 1.0, -rise.y));
    textureStore(pictures, id.xy, made.layer + 1u, vec4(normal.xz * 0.5 + 0.5, here.y, open));
}
