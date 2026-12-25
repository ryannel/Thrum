// Surfaces made by rule: what lies at a point of a shape, from its place in metres and a few numbers in
// its row of the material table. `laid_look` answers for one flat side of the shape; everything else here
// finds that side and turns the answer into what the light step reads.
//
// A pattern is a sum of two things. Its layout (joints, stripes, courses) is worked out here, each
// edge spread over what the pixel covers, so that it neither speckles nor crawls. Its grain comes
// from pictures that `grain.wgsl` made, whose smaller copies are means of the larger.

struct LaidRecord {
    kind: u32,
    first: vec3<f32>,
    second: vec3<f32>,
    // From new at 0 to worn out at 1.
    age: f32,
    // Metres: a plank's width, a tile's side, a brick's length.
    size: f32,
    turn: f32,
    // Metres that one step of the mesh's own coordinates is, or zero for a shape laid from its sides.
    wrap: vec2<f32>,
    // Metres that one step of the mesh's places is.
    scale: vec3<f32>,
    layer: u32,
    // `LAID_BOX`, `LAID_EDGED`, `LAID_OWN` and `LAID_LEVEL`.
    ways: u32,
    seed: u32,
    shift: vec3<f32>,
    rough: f32,
    metal: f32,
    // How high a picture is for its width.
    tall: f32,
}

// One side of a shape at a pixel, in metres across and up, and what the pixel covers of it.
struct LaidSide {
    at: vec2<f32>,
    dx: vec2<f32>,
    dy: vec2<f32>,
    wide: vec2<f32>,
    // The end of a piece of wood, across its grain.
    end: bool,
    // Too narrow a side of a box for the picture that hangs on it.
    small: bool,
}

struct LaidLook {
    colour: vec3<f32>,
    rough: f32,
    metal: f32,
    // How much of the sky it sees.
    open: f32,
    // Metres it rises over a metre across and up.
    rise: vec2<f32>,
}

fn laid_colour(packed: u32) -> vec3<f32> {
    let c = unpack4x8unorm(packed).rgb;
    return c * (c * (c * 0.305306011 + 0.682171111) + 0.012522878);
}

fn laid_record(material: MaterialRecord) -> LaidRecord {
    let ways = unpack2x16float(material.flags.w);
    let scale = vec3(bitcast<f32>(material.texture_layers.y), bitcast<f32>(material.texture_layers.z), material.surface.w);
    return LaidRecord(material.flags.y >> 24u, laid_colour(material.flags.y), laid_colour(material.flags.z),
        f32(material.flags.z >> 24u) / 255.0, ways.x, ways.y, unpack2x16float(material.texture_layers.x), scale,
        material.texture_layers.w & 255u, (material.texture_layers.w >> 8u) & 255u, material.texture_layers.w >> 16u, material.transmission.xyz,
        material.surface.y, material.surface.z, material.emissive_cutoff.w * LAID_TALLEST);
}

// Four numbers from 0 to 1 that belong to a cell.
fn laid_dice(cell: vec2<i32>, seed: u32) -> vec4<f32> {
    var v = vec4(u32(cell.x), u32(cell.y), seed, seed ^ 0x9E3779B9u) * 1664525u + 1013904223u;
    v.x += v.y * v.w; v.y += v.z * v.x; v.z += v.x * v.y; v.w += v.y * v.z;
    v = v ^ (v >> vec4(16u));
    v.x += v.y * v.w; v.y += v.z * v.x; v.z += v.x * v.y; v.w += v.y * v.z;
    return vec4<f32>(v & vec4(65535u)) / 65535.0;
}

// How much of a cell's own look is left where a pixel covers so much of the cell.
fn laid_apart(wide: vec2<f32>, cell: vec2<f32>) -> f32 {
    return 1.0 - smoothstep(0.3, 1.1, max(wide.x / cell.x, wide.y / cell.y));
}

struct LaidGrain {
    tone: f32,
    spots: f32,
    rough: f32,
    open: f32,
    rise: vec2<f32>,
}

// A grain with its squares laid `across` to the metre.
fn laid_grain(layer: u32, side: LaidSide, shift: vec2<f32>, across: vec2<f32>) -> LaidGrain {
    let sharp = exp2(view.mip_bias);
    let at = (side.at + shift) * across;
    let dx = side.dx * across * sharp;
    let dy = side.dy * across * sharp;
    let tones = textureSampleGrad(orm_textures, material_sampler, at, i32(layer), dx, dy);
    let lean = textureSampleGrad(normal_textures, material_sampler, at, i32(layer), dx, dy).xy * 2.0 - 1.004;
    let up = sqrt(max(1.0 - dot(lean, lean), 0.05));
    return LaidGrain(tones.r, tones.g, tones.b, tones.a, -lean / up);
}

// A grain that doesn't come again: every few squares it goes on from another place of the same one.
fn laid_grain_free(layer: u32, side: LaidSide, across: f32) -> LaidGrain {
    let where_ = laid_grain(GRAIN_WEAR, side, vec2(1.7, 0.6), vec2(across * 0.13)).spots * 9.0;
    let one = i32(floor(where_));
    let first = laid_grain(layer, side, laid_dice(vec2(one, 7), 31u).xy * 5.0, vec2(across));
    let second = laid_grain(layer, side, laid_dice(vec2(one + 1, 7), 31u).xy * 5.0, vec2(across));
    let share = smoothstep(0.3, 0.7, fract(where_) + 0.15 * (second.spots - first.spots));
    return LaidGrain(mix(first.tone, second.tone, share), mix(first.spots, second.spots, share),
        mix(first.rough, second.rough, share), mix(first.open, second.open, share), mix(first.rise, second.rise, share));
}

// How rough a glaze looks from so far that its slopes lie within one pixel.
fn laid_dulled(rough: f32, spread: f32) -> f32 {
    let glance = rough * rough;
    return pow(min(glance * glance + 2.0 * spread, 1.0), 0.25);
}

// `spread` is how far its slopes vary within the pixel.
struct LaidJoint { share: f32, rise: f32, near: f32, spread: f32 }

// Joints every `apart` metres, each `gap` wide and `deep`, with edges that round over within `bevel`.
fn laid_joint(at: f32, apart: f32, gap: f32, bevel: f32, deep: f32, wide: f32) -> LaidJoint {
    let off = at - round(at / apart) * apart;
    let reach = max(wide, 1e-5) * 0.5;
    let low = off - reach;
    let high = off + reach;
    let half = gap * 0.5;
    let blur = smoothstep(0.45, 1.0, wide / apart);
    let covered = (clamp(high, -half, half) - clamp(low, -half, half)) / (2.0 * reach);
    let bottom = smoothstep(vec2(half), vec2(half + bevel), abs(vec2(low, high)));
    return LaidJoint(mix(saturate(covered), gap / apart, blur),
        deep * (bottom.y - bottom.x) / (2.0 * reach) * (1.0 - blur),
        (1.0 - smoothstep(half, half + 4.0 * bevel, max(abs(off) - reach, 0.0))) * (1.0 - blur),
        deep * deep / bevel * saturate(wide / bevel - 0.5) * step(abs(off) - reach, half + bevel) / max(wide, 2.0 * bevel));
}

// The mean over a pixel of a wave that is 1 for `apart` metres and then -1 for as many.
fn laid_wave(at: f32, apart: f32, wide: f32) -> f32 {
    let reach = max(wide / apart, 1e-4) * 0.5;
    let ends = vec2(at / apart - reach, at / apart + reach) * 0.5;
    let climbed = abs(fract(ends) - 0.5) * 2.0;
    // What a box lets through of so fine a wave comes and goes as it meets the pixels.
    return (climbed.x - climbed.y) / (2.0 * reach) * (1.0 - smoothstep(0.8, 1.6, wide / apart));
}

// A colour made lighter or darker by a tone about a half.
fn laid_toned(colour: vec3<f32>, tone: f32, much: f32) -> vec3<f32> {
    return colour * max(1.0 + much * (tone - 0.5) * 2.0, 0.05);
}

// Some pieces are warmer and some cooler.
fn laid_warmth(share: f32) -> vec3<f32> { return mix(vec3(1.07, 1.0, 0.90), vec3(0.93, 1.0, 1.09), share); }

// The figure of a wallpaper, over a repeat one wide and `TALL` high whose rows step half a width aside. It
// is less than zero inside, in widths.
const LAID_PAPER_TALL: f32 = 1.5;
fn laid_figure(at: vec2<f32>) -> f32 {
    let row = floor(at.y / LAID_PAPER_TALL * 2.0);
    var p = vec2(fract(at.x + 0.5 * f32(i32(row) & 1)) - 0.5, (fract(at.y / LAID_PAPER_TALL * 2.0) - 0.5) * LAID_PAPER_TALL * 0.5);
    p.x = abs(p.x);
    // A flower of five petals that opens upward on a stem with two pairs of leaves.
    let bud = p - vec2(0.0, 0.10);
    let around = atan2(bud.x, bud.y);
    let petal = 0.135 * (0.62 + 0.38 * cos(around * 5.0)) * (0.78 + 0.30 * cos(around));
    var far = length(bud) - petal;
    far = max(far, 0.020 - length(bud));
    let stem = vec2(p.x - 0.006, max(abs(p.y + 0.13) - 0.12, 0.0));
    far = min(far, length(stem) - 0.006);
    for (var pair = 0u; pair < 2u; pair++) {
        let root = vec2(0.0, -0.20 + 0.085 * f32(pair));
        let lean = 0.55 + 0.30 * f32(pair);
        let along = vec2(sin(lean), cos(lean));
        let off = p - root;
        let up = dot(off, along) / (0.19 - 0.04 * f32(pair));
        let bend = dot(off, vec2(along.y, -along.x)) - 0.045 * up * (1.0 - up);
        let leaf = abs(bend) - 0.030 * sin(saturate(up) * 3.14159) * (1.0 - 0.35 * up);
        far = min(far, max(leaf, max(-up, up - 1.0) * 0.15));
    }
    // Small seeds between the figures.
    let seed = length(vec2(p.x - 0.5, p.y)) - 0.022;
    let bead = length(vec2(abs(p.x - 0.5), abs(p.y)) - vec2(0.0, 0.075)) - 0.012;
    return min(far, min(seed, bead));
}

fn laid_stripes(laid: LaidRecord, side: LaidSide) -> LaidLook {
    let share = 0.5 - 0.5 * laid_wave(side.at.x, laid.size, side.wide.x);
    let paper = laid_grain(GRAIN_PLASTER, side, vec2(0.0), vec2(1.6));
    let colour = laid_toned(mix(laid.first, laid.second, share), paper.tone, 0.10);
    return LaidLook(colour, laid.rough + 0.12 * (0.5 - share) + 0.1 * (paper.rough - 0.5), laid.metal, 1.0, paper.rise * 0.35);
}

fn laid_paper(laid: LaidRecord, side: LaidSide) -> LaidLook {
    let far = laid_figure(side.at / laid.size) * laid.size;
    let pixel = max(max(side.wide.x, side.wide.y), 1e-5);
    // The figure covers a seventh of the wall.
    let share = mix(saturate(0.5 - far / pixel), 0.14, smoothstep(0.10, 0.45, pixel / laid.size));
    let paper = laid_grain(GRAIN_PLASTER, side, vec2(0.0), vec2(1.6));
    let colour = laid_toned(mix(laid.first, laid.second, share), paper.tone, 0.12);
    // The figure is pressed in silk.
    return LaidLook(colour, laid.rough - 0.30 * share + 0.1 * (paper.rough - 0.5), laid.metal, 1.0, paper.rise * 0.35);
}

fn laid_wood(laid: LaidRecord, side: LaidSide) -> LaidLook {
    // What is wider than a tree is glued from boards side by side.
    let board = select(floor(side.at.y / 0.21), 0.0, side.end);
    let dice = laid_dice(vec2(3, i32(board)), laid.seed);
    let grain = laid_grain(GRAIN_WOOD, side, dice.xy * vec2(2.0, 0.25), vec2(0.5, 4.0));
    var colour = laid_toned(laid.first, grain.tone + 0.03, 0.55)
        * mix(vec3(1.0), laid_warmth(0.3 + 0.4 * dice.z) * (0.93 + 0.14 * dice.w), laid_apart(side.wide, vec2(1.0, 0.21)));
    colour = mix(colour, laid.second, 0.30 * smoothstep(0.50, 0.05, grain.tone));
    if side.end { colour *= 0.74; }
    return LaidLook(colour, laid.rough + 0.35 * (grain.rough - 0.5), laid.metal, 1.0, grain.rise * 0.8);
}

fn laid_planks(laid: LaidRecord, side: LaidSide) -> LaidLook {
    let wide = laid.size;
    let long = wide * 14.0;
    let row = floor(side.at.y / wide);
    let step = laid_dice(vec2(i32(row), 11), 77u);
    let along = side.at.x + step.x * long;
    let cell = vec2(i32(floor(along / long)), i32(row));
    let dice = laid_dice(cell, 91u);
    let apart = laid_apart(side.wide, vec2(long, wide));
    let gap = max(0.0022, wide * 0.018) * (1.0 + 1.2 * laid.age);
    let rows = laid_joint(side.at.y, wide, gap, 0.003 + 0.003 * laid.age, 0.0035, side.wide.y);
    let ends = laid_joint(along, long, gap, 0.003, 0.0035, side.wide.x);
    let thin = 1.0 - smoothstep(0.4, 1.0, side.wide.y / wide);
    let joint = 1.0 - (1.0 - rows.share) * (1.0 - ends.share * thin);
    let shift = vec2(dice.x * 2.0, dice.y * 0.25 - row * wide * 0.37);
    let grain = laid_grain(GRAIN_WOOD, side, shift, vec2(0.5, 4.0));
    var colour = laid_toned(laid.first, grain.tone + 0.03, 0.58);
    colour *= mix(vec3(1.0), laid_warmth(dice.w) * (0.76 + 0.48 * dice.z), apart);
    // Feet and brooms leave dirt along the joints, and wear the edges pale.
    let near = max(rows.near, ends.near * thin);
    colour *= 1.0 - near * (0.14 + 0.30 * laid.age);
    colour = mix(colour, laid.second, joint);
    let tilt = (dice.yz - 0.5) * vec2(0.004, 0.016) * apart;
    return LaidLook(colour, mix(laid.rough + 0.30 * (grain.rough - 0.5) + 0.08 * (dice.w - 0.5) * apart, 0.95, joint),
        laid.metal * (1.0 - joint), 1.0 - 0.55 * joint - 0.18 * near,
        (grain.rise * 0.8 + tilt) * (1.0 - joint) + vec2(ends.rise * thin, rows.rise));
}

fn laid_tiles(laid: LaidRecord, side: LaidSide, checked: bool) -> LaidLook {
    let size = laid.size;
    let cell = vec2<i32>(floor(side.at / size));
    let dice = laid_dice(cell, 131u);
    let apart = laid_apart(side.wide, vec2(size));
    let gap = select(max(0.0022, size * 0.018), 0.0012, checked);
    let bevel = select(max(0.0022, size * 0.016), 0.0012, checked);
    let up = laid_joint(side.at.y, size, gap, bevel, 0.0022, side.wide.y);
    let over = laid_joint(side.at.x, size, gap, bevel, 0.0022, side.wide.x);
    let joint = 1.0 - (1.0 - up.share) * (1.0 - over.share);
    let spread = up.spread + over.spread;
    let glaze = laid_grain(GRAIN_PLASTER, side, dice.xy, vec2(2.2));
    var face = laid.first;
    var fill = laid.second;
    if checked {
        let share = 0.5 - 0.5 * laid_wave(side.at.x, size, side.wide.x) * laid_wave(side.at.y, size, side.wide.y);
        face = mix(laid.first, laid.second, share);
        fill = min(laid.first, laid.second) * 0.45;
    }
    var colour = laid_toned(face, glaze.tone, 0.10) * (1.0 + 0.14 * (dice.z - 0.5) * apart);
    var rough = laid.rough + 0.16 * (glaze.rough - 0.5) + 0.05 * (dice.w - 0.5) * apart;
    // With the years the joints take dirt, and here and there a tile cracks.
    let near = max(up.near, over.near);
    let cracked = step(dice.w, laid.age * 0.35) * (1.0 - smoothstep(0.0, 0.05, glaze.spots)) * apart;
    colour *= (1.0 - 0.22 * laid.age * near) * (1.0 - 0.7 * cracked);
    fill *= 1.0 - 0.55 * laid.age;
    colour = mix(colour, fill, joint);
    rough = laid_dulled(mix(rough, 0.92, joint), spread);
    let tilt = (dice.xy - 0.5) * 0.010 * apart;
    return LaidLook(colour, rough, laid.metal * (1.0 - joint), 1.0 - 0.35 * joint,
        glaze.rise * 0.25 + tilt * (1.0 - joint) + vec2(over.rise, up.rise));
}

fn laid_brick(laid: LaidRecord, side: LaidSide) -> LaidLook {
    let long = laid.size;
    let high = long / 3.0;
    let grain = laid_grain(GRAIN_STONE, side, vec2(0.0), vec2(2.6));
    // Edges are not straight: they were moulded, and then they chipped.
    let rag = (grain.tone - 0.5) * (0.004 + 0.008 * laid.age) * (1.0 - smoothstep(0.002, 0.012, side.wide.y));
    let row = floor(side.at.y / high);
    let along = side.at.x + 0.5 * long * f32(i32(row) & 1);
    let cell = vec2(i32(floor(along / long)), i32(row));
    let dice = laid_dice(cell, 171u);
    let apart = laid_apart(side.wide, vec2(long, high));
    let gap = long * 0.046;
    let bevel = long * (0.018 + 0.02 * laid.age);
    let deep = 0.0045 + 0.004 * laid.age;
    let beds = laid_joint(side.at.y + rag, high, gap, bevel, deep, side.wide.y);
    let ends = laid_joint(along + rag, long, gap, bevel, deep, side.wide.x);
    let thin = 1.0 - smoothstep(0.35, 1.0, side.wide.y / high);
    // Far off, a bed's courses run together and leave the mean of their upright joints.
    let upright = mix(gap / long, ends.share, thin);
    let joint = 1.0 - (1.0 - beds.share) * (1.0 - upright);
    let face = laid_grain(GRAIN_STONE, side, dice.xy, vec2(1.7));
    var colour = laid_toned(laid.first, face.tone, 0.42);
    // Some came out of the kiln darker than others.
    let burnt = smoothstep(0.72, 1.0, dice.z);
    colour *= mix(vec3(1.0), laid_warmth(dice.w) * (0.80 + 0.36 * dice.x) * (1.0 - 0.42 * burnt), apart);
    let near = max(beds.near, ends.near * thin);
    colour *= 1.0 - 0.10 * near;
    let mortar = laid_toned(laid.second, grain.tone, 0.40) * (1.0 - 0.30 * laid.age);
    colour = mix(colour, mortar, joint);
    return LaidLook(colour, mix(laid.rough + 0.2 * (face.rough - 0.5), 0.95, joint), 0.0,
        (1.0 - 0.42 * joint) * mix(1.0, face.open, 0.6),
        mix(face.rise * 0.75, grain.rise * 0.5, joint) + vec2(ends.rise * thin, beds.rise));
}

// The joint nearest a place among joints that stand `apart` metres from one another, but none of them
// evenly: the piece it is in, how wide that piece is, and the way to its nearer edge.
struct LaidPiece { index: i32, wide: f32, edge: f32 }
fn laid_piece(at: f32, apart: f32, uneven: f32, row: i32, seed: u32) -> LaidPiece {
    let base = i32(floor(at / apart));
    var low = 0.0;
    var high = 0.0;
    var index = base;
    var edges: array<f32, 4>;
    for (var step = 0; step < 4; step++) {
        let joint = base + step - 1;
        edges[step] = (f32(joint) + uneven * (laid_dice(vec2(joint, row), seed).x - 0.5)) * apart;
    }
    low = edges[1]; high = edges[2];
    if at < edges[1] { low = edges[0]; high = edges[1]; index = base - 1; }
    if at >= edges[2] { low = edges[2]; high = edges[3]; index = base + 1; }
    return LaidPiece(index, high - low, select(at - high, at - low, at - low < high - at));
}

fn laid_stone(laid: LaidRecord, side: LaidSide) -> LaidLook {
    let long = laid.size;
    let high = long * 0.52;
    let grain = laid_grain(GRAIN_STONE, side, vec2(0.0), vec2(1.25));
    let rag = (grain.tone - 0.5) * long * (0.05 + 0.05 * laid.age) * (1.0 - smoothstep(0.01, 0.06, side.wide.y / long));
    let row = laid_piece(side.at.y + rag, high, 0.42, 0, 211u);
    let stone = laid_piece(side.at.x + rag + 0.5 * long * f32(row.index & 1), long, 0.62, row.index, 223u);
    let dice = laid_dice(vec2(stone.index, row.index), 227u);
    let apart = laid_apart(side.wide, vec2(long, high));
    let gap = long * 0.030;
    let bevel = long * (0.055 + 0.03 * laid.age);
    // A joint far from every other stands by itself.
    let beds = laid_joint(row.edge, 1e3, gap, bevel, long * 0.020, side.wide.y);
    let ends = laid_joint(stone.edge, 1e3, gap, bevel, long * 0.020, side.wide.x);
    let thin = 1.0 - smoothstep(0.35, 1.0, side.wide.y / high);
    let level = 1.0 - smoothstep(0.35, 1.0, side.wide.x / long);
    let up = mix(gap / high, beds.share, thin);
    let over = mix(gap / long, ends.share, thin * level);
    let joint = 1.0 - (1.0 - up) * (1.0 - over);
    let face = laid_grain(GRAIN_STONE, side, dice.xy, vec2(0.9));
    var colour = laid_toned(laid.first, face.tone, 0.50);
    colour *= mix(vec3(1.0), laid_warmth(dice.w) * (0.72 + 0.52 * dice.z), apart);
    let near = max(beds.near * thin, ends.near * thin * level);
    // Moss and soot begin in the joints.
    colour *= 1.0 - (0.12 + 0.25 * laid.age) * near;
    let mortar = laid_toned(laid.second, grain.tone, 0.4);
    colour = mix(colour, mortar, joint);
    let tilt = (dice.yz - 0.5) * 0.09 * apart * (1.0 - joint);
    return LaidLook(colour, mix(laid.rough + 0.2 * (face.rough - 0.5), 0.95, joint), 0.0,
        (1.0 - 0.45 * joint) * (1.0 - 0.15 * near) * mix(1.0, face.open, 0.7),
        face.rise * mix(1.25, 0.5, joint) + tilt + vec2(ends.rise * thin * level, beds.rise * thin));
}

fn laid_plaster(laid: LaidRecord, side: LaidSide) -> LaidLook {
    let scale = 1.0 / laid.size;
    let grain = laid_grain(GRAIN_PLASTER, side, vec2(0.0), vec2(scale));
    let fine = laid_grain(GRAIN_STONE, side, vec2(0.0), vec2(3.7));
    let broad = laid_grain(GRAIN_WEAR, side, vec2(0.4), vec2(0.23)).tone;
    var colour = laid_toned(laid.first, 0.6 * grain.tone + 0.2 * fine.tone + 0.2 * broad, 0.32);
    var rough = laid.rough + 0.25 * (grain.rough - 0.5);
    var rise = grain.rise * 1.7 + fine.rise * 0.12;
    var open = 1.0;
    if laid.age > 0.0 {
        // First it cracks, and past the middle of its life it comes away in pieces.
        let crack = (1.0 - smoothstep(0.0, 0.016 + 0.03 * laid.age, grain.spots)) * smoothstep(0.05, 0.35, laid.age);
        colour *= 1.0 - 0.60 * crack;
        let coat = laid_grain_free(GRAIN_WEAR, side, 0.42).spots + 0.10 * (fine.tone - 0.5);
        let lost = 0.9 * max(laid.age - 0.4, 0.0);
        let gone = smoothstep(0.012, -0.012, coat - lost);
        let rim = smoothstep(0.05, 0.0, abs(coat - lost)) * step(0.001, lost);
        open = 1.0 - 0.2 * crack;
        if gone > 0.0 {
            // The bricks that it was laid on, dull with its dust.
            var wall = laid;
            wall.first = laid.second;
            wall.second = mix(laid.first, laid.second, 0.45) * 0.75;
            wall.size = 0.22;
            wall.rough = 0.9;
            let under = laid_brick(wall, side);
            colour = mix(colour, under.colour * (1.0 - 0.45 * rim), gone);
            rough = mix(rough, under.rough, gone);
            rise = mix(rise, under.rise, gone);
            open = mix(open, under.open * (1.0 - 0.35 * rim), gone);
        }
        colour *= 1.0 + 0.10 * rim * (1.0 - gone);
    }
    return LaidLook(colour, rough, 0.0, open, rise);
}

fn laid_cloth(laid: LaidRecord, side: LaidSide) -> LaidLook {
    // Sixty-four threads of two and a half millimetres.
    var weave = laid_grain(GRAIN_CLOTH, side, vec2(0.0), vec2(6.25));
    // They run together while each still has two pixels, before they beat against them.
    let threads = 1.0 - smoothstep(0.22, 0.5, max(side.wide.x, side.wide.y) * 400.0);
    weave = LaidGrain(mix(0.38, weave.tone, threads), 0.5, 0.5, mix(0.8, weave.open, threads), weave.rise * threads);
    let soft = laid_grain(GRAIN_PLASTER, side, vec2(0.3), vec2(1.1));
    // Thick and thin places of its yarn, which are seen from farther off than its threads.
    var turned = side;
    turned.at = side.at.yx; turned.dx = side.dx.yx; turned.dy = side.dy.yx;
    let yarn = laid_grain(GRAIN_WOOD, side, vec2(0.1), vec2(2.1, 8.3)).tone
        + laid_grain(GRAIN_WOOD, turned, vec2(0.6), vec2(2.3, 7.1)).tone - 1.0;
    // Threads one way are of one colour and those the other way of the second.
    let share = 0.5 - 0.5 * laid_wave(side.at.x, laid.size, side.wide.x) * laid_wave(side.at.y, laid.size, side.wide.y);
    var colour = mix(laid.first, laid.second, share);
    colour = laid_toned(colour, weave.tone + 0.12, 0.55) * (1.0 + 0.16 * (soft.tone - 0.5) + 0.34 * yarn);
    return LaidLook(colour, laid.rough, laid.metal, mix(1.0, weave.open, 0.7), weave.rise * 0.8 + soft.rise * 1.2);
}

fn laid_rust(laid: LaidRecord, side: LaidSide, edge: f32) -> LaidLook {
    let scale = vec2(1.0 / laid.size);
    let grain = laid_grain_free(GRAIN_RUST, side, scale.x);
    let brushed = laid_grain(GRAIN_WOOD, side, vec2(0.0), vec2(0.6, 9.0));
    let left = 1.0 - laid.age - 0.55 * edge;
    let eaten = smoothstep(left - 0.05, left + 0.05, grain.spots) * step(0.002, laid.age);
    let stained = smoothstep(left - 0.30, left, grain.spots) * step(0.002, laid.age);
    let old = mix(laid.second * vec3(0.45, 0.36, 0.33), laid.second * vec3(1.30, 1.10, 0.88), saturate(grain.tone * 1.4 - 0.2));
    var colour = laid_toned(laid.first, brushed.tone, 0.14);
    colour = mix(colour, colour * mix(vec3(1.0), laid.second * 2.2, 0.55), stained);
    colour = mix(colour, old, eaten);
    return LaidLook(colour, mix(laid.rough + 0.2 * (brushed.rough - 0.5) + 0.2 * stained, 0.92, eaten),
        laid.metal * (1.0 - eaten), 1.0 - 0.15 * eaten * (1.0 - grain.tone), mix(brushed.rise * 0.15, grain.rise * 1.3, eaten));
}

// Pictures that a game brings, or that ground is made of.
fn laid_picture(laid: LaidRecord, side: LaidSide, hung: bool) -> LaidLook {
    let covers = vec2(laid.size, laid.size * laid.tall);
    let sharp = exp2(view.mip_bias);
    var at = side.at / covers;
    if hung { at += 0.5; }
    let pixel = max(abs(side.dx), abs(side.dy)) / covers;
    let shown = saturate((min(at, 1.0 - at) + 0.5 * pixel) / max(pixel, vec2(1e-6)));
    // A picture's own rows run down.
    at.y = 1.0 - at.y;
    let flip = vec2(1.0, -1.0) * sharp / covers;
    let first = textureSampleGrad(base_textures, material_sampler, at, i32(laid.layer), side.dx * flip, side.dy * flip);
    let second = textureSampleGrad(emissive_textures, material_sampler, at, i32(laid.layer), side.dx * flip, side.dy * flip);
    if hung {
        // Its fourth part is how much of the picture is there.
        let there = first.a * shown.x * shown.y * select(1.0, 0.0, side.small);
        return LaidLook(mix(laid.second, first.rgb * first.rgb * laid.first, there), laid.rough, laid.metal, 1.0, vec2(0.0));
    }
    let lean = second.xy * 2.0 - 1.0;
    let up = sqrt(max(1.0 - dot(lean, lean), 0.05));
    return LaidLook(first.rgb * first.rgb * laid.first, saturate(second.z * laid.rough), laid.metal, second.w,
        vec2(-lean.x, lean.y) / up);
}

fn laid_look(laid: LaidRecord, side: LaidSide, edge: f32) -> LaidLook {
    switch laid.kind {
        case LAID_STRIPES: { return laid_stripes(laid, side); }
        case LAID_CHECKS: { return laid_tiles(laid, side, true); }
        case LAID_PAPER: { return laid_paper(laid, side); }
        case LAID_WOOD: { return laid_wood(laid, side); }
        case LAID_PLANKS: { return laid_planks(laid, side); }
        case LAID_TILES: { return laid_tiles(laid, side, false); }
        case LAID_BRICK: { return laid_brick(laid, side); }
        case LAID_STONE: { return laid_stone(laid, side); }
        case LAID_PLASTER: { return laid_plaster(laid, side); }
        case LAID_CLOTH: { return laid_cloth(laid, side); }
        case LAID_RUST: { return laid_rust(laid, side, edge); }
        case LAID_COAT: { return LaidLook(laid.first, laid.rough, laid.metal, 1.0, vec2(0.0)); }
        case LAID_PICTURE: { return laid_picture(laid, side, false); }
        default: { return laid_picture(laid, side, true); }
    }
}

// What the years do to any of them: stains, and scratches that a low light finds.
fn laid_aged(laid: LaidRecord, side: LaidSide, look: LaidLook) -> LaidLook {
    var aged = look;
    let wear = laid_grain_free(GRAIN_WEAR, side, 0.42);
    let stain = smoothstep(0.30, 1.05, wear.tone) * laid.age;
    aged.colour *= mix(vec3(1.0), vec3(0.68, 0.62, 0.54), stain);
    let scratch = wear.rough * laid.age * 0.5;
    aged.colour = mix(aged.colour, aged.colour * 1.35 + 0.012, scratch);
    aged.rough = saturate(aged.rough + 0.14 * laid.age + 0.18 * stain + 0.15 * scratch);
    return aged;
}

struct LaidSurface { material: MaterialRecord, normal: vec3<f32> }

// The material and the normal that the light step reads where a surface made by rule lies.
fn laid_surface(input: VertexOutput, material: MaterialRecord, normal: vec3<f32>) -> LaidSurface {
    // Every slope is read before the branch, for the reason `faces_sun` gives.
    let across = dpdx(input.world_position);
    let down = dpdy(input.world_position);
    var local = laid_place;
    // Level ground goes on for tens of kilometres, too far for its own corners to say where in it a pixel is.
    if (material.flags.x & LAID) != 0u && ((material.texture_layers.w >> 8u) & LAID_LEVEL) != 0u {
        local = laid_ground(input);
    }
    let local_dx = dpdx(local);
    let local_dy = dpdy(local);
    let uv_dx = dpdx(input.uv);
    let uv_dy = dpdy(input.uv);
    let size = dot(across, cross(down, normal));
    let slopes = dot(across, across) + dot(down, down) + dot(local_dx, local_dx) + dot(local_dy, local_dy)
        + dot(uv_dx, uv_dx) + dot(uv_dy, uv_dy);
    if (material.flags.x & LAID) == 0u || slopes >= 1e30 { return LaidSurface(material, normal); }

    let laid = laid_record(material);
    // The way up a coordinate of the surface is, in the world, from how much it changes over a pixel.
    let steep = select(0.0, 1.0 / size, abs(size) > 1e-20);
    let over_x = cross(down, normal) * steep;
    let over_y = cross(normal, across) * steep;

    let own = normalize(laid_facing / laid.scale);
    var shares = vec3(1.0, 0.0, 0.0);
    // The flat ends of a column are laid as any other flat side is.
    let whole = (laid.ways & LAID_OWN) != 0u;
    let wrapped = laid.wrap.x > 0.0 && (whole || laid.wrap.y == 0.0 || abs(own.y) < 0.9);
    if !wrapped {
        let near = pow(abs(own), vec3(7.0));
        shares = max(near / (near.x + near.y + near.z) - 0.10, vec3(0.0));
        shares /= shares.x + shares.y + shares.z;
    }
    let placed = local * laid.scale;
    let place = placed + laid.shift;
    let place_dx = local_dx * laid.scale;
    let place_dy = local_dy * laid.scale;
    let half = laid.scale * 0.5;
    var found = LaidLook(vec3(0.0), 0.0, 0.0, 0.0, vec2(0.0));
    var bend = vec3(0.0);
    for (var axis = 0u; axis < 3u; axis++) {
        let share = shares[axis];
        if share <= 0.0 { continue; }
        // Across and up as somebody sees them who looks at this side.
        var u = vec3(0.0);
        var v = vec3(0.0, 1.0, 0.0);
        let front = select(-1.0, 1.0, own[axis] >= 0.0);
        switch axis {
            case 0u: { u.z = -front; }
            case 1u: { u.x = 1.0; v = vec3(0.0, 0.0, -front); }
            default: { u.x = front; }
        }
        var side: LaidSide;
        side.at = vec2(dot(place, u), dot(place, v));
        side.dx = vec2(dot(place_dx, u), dot(place_dx, v));
        side.dy = vec2(dot(place_dy, u), dot(place_dy, v));
        if wrapped {
            side.at = input.uv * laid.wrap + vec2(0.0, laid.shift.y);
            side.dx = uv_dx * laid.wrap;
            side.dy = uv_dy * laid.wrap;
            if !whole {
                side.at.y = place.y; side.dx.y = place_dx.y; side.dy.y = place_dy.y;
            }
        }
        let rise_u = over_x * side.dx.x + over_y * side.dy.x;
        let rise_v = over_x * side.dx.y + over_y * side.dy.y;

        let ends = vec2(dot(half, abs(u)), dot(half, abs(v)));
        side.small = (laid.ways & LAID_BOX) != 0u && any(ends * 3.0 < vec2(laid.size, laid.size * laid.tall));
        // A box's edges are a little round, and wear first.
        var edge = 0.0;
        if (laid.ways & LAID_EDGED) != 0u {
            let off = vec2(dot(placed, u), dot(placed, v));
            let pixel = abs(side.dx) + abs(side.dy);
            let round_ = min(vec2(0.0022 + 0.004 * laid.age), ends * 0.25);
            let wide = max(round_, pixel * 1.2);
            let near = max(1.0 - (ends - abs(off)) / wide, vec2(0.0));
            let turn = sign(off) * near * near * (round_ / wide);
            bend += (rise_u * turn.x + rise_v * turn.y) * share * 1.1;
            let rub = max(1.0 - (ends - abs(off)) / (0.005 + 0.022 * laid.age), vec2(0.0));
            edge = max(rub.x, rub.y);
        }

        var up_u = rise_u;
        var up_v = rise_v;
        // Wood runs along the longest way of its piece, and boards run as they are turned.
        var swapped = wrapped && (laid.kind == LAID_WOOD || laid.kind == LAID_PLANKS);
        if (laid.ways & LAID_BOX) != 0u && laid.kind == LAID_WOOD {
            let along = vec3(half.x >= half.y && half.x >= half.z, half.y > half.x && half.y >= half.z, half.z > half.x && half.z > half.y);
            swapped = (along[1u] && axis != 1u) || (along[2u] && axis == 1u);
            side.end = along[axis];
        }
        // The end of a trunk or a beam shows its rings, about a heart that a beam was cut beside.
        if laid.kind == LAID_WOOD && laid.wrap.x > 0.0 && !wrapped && axis == 1u { side.end = true; }
        if side.end {
            let heart = select(vec2(0.0), vec2(0.4, 1.3) * ends + 0.02, (laid.ways & LAID_BOX) != 0u);
            let off = vec2(dot(placed, u), dot(placed, v)) + heart;
            let out = off / max(length(off), 1e-5);
            side.at = vec2(0.4, length(off));
            side.dx = vec2(0.0, dot(out, side.dx));
            side.dy = vec2(0.0, dot(out, side.dy));
            up_u = vec3(0.0);
            up_v = rise_u * out.x + rise_v * out.y;
            swapped = false;
        }
        if swapped {
            side.at = side.at.yx; side.dx = side.dx.yx; side.dy = side.dy.yx;
            up_u = rise_v; up_v = rise_u;
        }
        if laid.turn != 0.0 && !side.end {
            let way = vec2(cos(laid.turn), sin(laid.turn));
            let turned = mat2x2(way.x, -way.y, way.y, way.x);
            side.at = turned * side.at; side.dx = turned * side.dx; side.dy = turned * side.dy;
            let old = up_u;
            up_u = old * way.x + up_v * way.y;
            up_v = up_v * way.x - old * way.y;
        }
        side.wide = abs(side.dx) + abs(side.dy);

        var look = laid_look(laid, side, edge);
        if laid.age > 0.0 && laid.kind != LAID_RUST { look = laid_aged(laid, side, look); }
        if edge > 0.0 && laid.age > 0.0 && laid.kind != LAID_RUST {
            let rubbed = smoothstep(0.35, 0.75, edge * (0.5 + laid.age) + 0.5 * (look.rough - laid.rough));
            look.colour = mix(look.colour, look.colour * 1.5 + 0.02, rubbed * 0.7);
        }
        found.colour += look.colour * share;
        found.rough += look.rough * share;
        found.metal += look.metal * share;
        found.open += look.open * share;
        bend -= (up_u * look.rise.x + up_v * look.rise.y) * share;
    }

    var made = material;
    made.base = vec4(clamp(found.colour, vec3(0.0), vec3(1.0)), 1.0);
    made.surface = vec4(saturate(found.open), clamp(found.rough, 0.04, 1.0), saturate(found.metal), 1.0);
    made.flags = vec4(0u);
    made.texture_layers = vec4(0u);
    made.transmission = vec4(1.0, 1.0, 1.0, 0.0);
    return LaidSurface(made, normalize(normal + bend));
}

// What `LaidVertexOutput` has over `VertexOutput`, for the pixel an entry shades: where it is in its mesh,
// and which way that side of the mesh faces.
var<private> laid_place: vec3<f32>;
var<private> laid_facing: vec3<f32>;

struct LaidVertexOutput {
    @builtin(position) @invariant position: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) @interpolate(flat) material: u32,
    @location(2) normal: vec3<f32>,
    @location(3) world_position: vec3<f32>,
    @location(4) clip_delta: vec4<f32>,
    @location(5) @interpolate(flat) history_valid: u32,
    @location(6) current_clip: vec4<f32>,
    @location(8) @interpolate(flat) plant_cover: vec2<f32>,
    @location(9) place: vec3<f32>,
    @location(10) facing: vec3<f32>,
}

fn laid_vertex_at(vertex_index: u32, slot: u32) -> LaidVertexOutput {
    let plain = vertex_at(vertex_index, slot);
    let vertex = mesh_vertices[vertex_index];
    return LaidVertexOutput(plain.position, plain.uv, plain.material, plain.normal, plain.world_position,
        plain.clip_delta, plain.history_valid, plain.current_clip, plain.plant_cover,
        vertex.a.xyz, vec3(vertex.a.w, vertex.b.xy));
}

@vertex fn laid_vertex(@builtin(vertex_index) vertex_index: u32,
    @builtin(instance_index) instance_index: u32) -> LaidVertexOutput {
    return laid_vertex_at(vertex_index, instance_index);
}

@vertex fn laid_compacted_vertex(@builtin(vertex_index) vertex_index: u32,
    @builtin(instance_index) instance_index: u32) -> LaidVertexOutput {
    return laid_vertex_at(vertex_index, visible[instance_index]);
}

fn laid_shade(input: VertexOutput, receiver: ShadowReceiver, front_facing: bool, shadowed: bool) -> vec4<f32> {
    if scene_plant_dissolve && plant_dissolved(input.position.xy, input.plant_cover) { discard; }
    let laid = laid_surface(input, read_surface_material(input), normalize(input.normal));
    // No row of the table has pictures of its own here: the arrays hold the grains.
    return shade_texels(input, receiver, front_facing, shadowed, laid.material, laid.normal,
        vec4(1.0), vec4(1.0), vec4(1.0));
}
