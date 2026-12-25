// Which blades of grass a picture draws. Every tile of ground has the same endless list of places,
// spread evenly however many of them are taken, and a tile takes as many as its distance asks for. A
// blade begins as nothing where its tile first asks for it, so none comes or goes at once.
@group(0) @binding(0) var<uniform> grass: GrassFrame;
// Its first tile, and the first of the level's pieces that stand on it with their count.
struct GrassBlock { square: GroundPatch, first: vec2<i32>, pieces: vec2<u32> }
@group(0) @binding(1) var<storage, read> blocks: array<GrassBlock>;
// Who walks through the grass, and what of the level stands on it.
struct GrassAmong { walks: array<GrassWalk, GRASS_WALKS>, pieces: array<GrassPiece> }
@group(0) @binding(2) var<storage, read> among: GrassAmong;

struct GrassJobs { count: atomic<u32>, y: u32, z: u32, lost: u32 }
// Places of one tile: its block with the tile and the bunch, and which walks part them.
struct GrassBunch { places: u32, pad: u32, parts: vec2<u32> }
@group(2) @binding(0) var<storage, read_write> jobs: GrassJobs;
@group(2) @binding(1) var<storage, read_write> asked: array<GrassBunch>;
@group(2) @binding(2) var<storage, read_write> tally: GrassTally;

@group(3) @binding(0) var<storage, read> bunches: array<GrassBunch>;
@group(3) @binding(1) var<storage, read_write> settled: GrassTally;
@group(3) @binding(2) var<storage, read_write> blades: array<GrassBlade>;

const GRASS_BUNCH: u32 = 64u;

fn grass_mixed(tile: vec2<i32>, number: u32) -> vec2<f32> {
    var m = (u32(tile.x) * 198491317u) ^ (u32(tile.y) * 6542989u) ^ (number * 0x9E3779B1u + 0x7FC0A871u);
    m = (m ^ (m >> 16u)) * 0x45D9F3Bu;
    m = (m ^ (m >> 16u)) * 0x45D9F3Bu;
    m = m ^ (m >> 16u);
    return vec2(f32(m & 65535u), f32(m >> 16u)) / 65535.0;
}

struct GrassGround { height: f32, normal: vec3<f32>, cell: vec2<i32>, part: vec2<f32> }

// The drawn ground under a point, in cells of the land. The corners round it have slid as the
// picture's do, so nothing floats or sinks while a coarser patch takes over.
fn grass_ground(at: vec2<f32>, square: GroundPatch) -> GrassGround {
    let level = square.shape.x;
    let page = square.shape.y;
    let stride = f32(1u << level);
    let slid = ground_slid(at, level, square.shape.z, square.shape.w);
    let local = (at - vec2<f32>(square.corners.zw)) / stride;
    let pair = floor(local * 0.5);
    let along = local - pair * 2.0;
    let bend = 1.0 - slid;
    let second = along >= vec2(bend);
    let part = select(along / max(bend, 1e-3), (along - bend) / (2.0 - bend), second);
    let cell = clamp(vec2<i32>(pair) * 2 + select(vec2(0), vec2(1), second), vec2(0), vec2(63));
    let east = part.x > part.y;
    let middle = cell + select(vec2(0, 1), vec2(1, 0), east);
    let shares = vec3(1.0 - max(part.x, part.y), abs(part.x - part.y), min(part.x, part.y));
    let corners = array<vec2<i32>, 3>(cell, middle, cell + vec2(1));
    var height = 0.0;
    var rise = vec2(0.0);
    for (var corner = 0; corner < 3; corner++) {
        let texel = corners[corner] + vec2(2);
        let even = texel - (corners[corner] & vec2(1));
        var one = ground_height(page, texel);
        if slid > 0.0 { one = mix(one, ground_height(page, even), slid); }
        height += one * shares[corner];
        rise += ground_rise(page, texel, 1, stride * ground.cell) * shares[corner];
    }
    return GrassGround(height, normalize(vec3(-rise.x, 1.0, -rise.y)), cell, part);
}

fn grass_seen(at: vec3<f32>, round: f32) -> bool {
    let clip = grass.clip * vec4(at, 1.0);
    let x = vec3(grass.clip[0].x, grass.clip[1].x, grass.clip[2].x);
    let y = vec3(grass.clip[0].y, grass.clip[1].y, grass.clip[2].y);
    let w = vec3(grass.clip[0].w, grass.clip[1].w, grass.clip[2].w);
    return clip.w > -round
        && abs(clip.x) < clip.w + round * (length(x) + length(w))
        && abs(clip.y) < clip.w + round * (length(y) + length(w));
}

// The tallest, the thickest and the most flowery grass of the soils round a tile. Its blades crowd to
// tufts, and so may stand a little beside it.
fn grass_grown(at: vec2<f32>, square: GroundPatch) -> vec3<f32> {
    let local = at - vec2<f32>(square.corners.zw);
    let beside = GRASS_CROWDS / ground.cell;
    let low = clamp(vec2<i32>(floor(local - beside)), vec2(0), vec2(64));
    let high = clamp(vec2<i32>(ceil(local + grass.cells + beside)), vec2(0), vec2(64));
    var most = vec3(0.0);
    for (var z = low.y; z <= high.y; z++) {
        for (var x = low.x; x <= high.x; x++) {
            let corner = textureLoad(ground_near, vec2(x, z), square.picture.x, 0).r;
            let first = ground_soils[corner & 127u].grows;
            let second = ground_soils[(corner >> 8u) & 127u].grows;
            if first.x > 0.0 { most = max(most, first.xyw); }
            if (corner >> 16u) > 0u && second.x > 0.0 { most = max(most, second.xyw); }
        }
    }
    return most;
}

// How many flowers a tile has so far off that a pixel covers so much: no more than one blade in four,
// and so few that none is smaller than a pixel. The fewer there are, the larger each is, so that they
// cover as much of the ground from near and from far.
fn grass_flowers(many: f32, blades: f32, covers: f32) -> f32 {
    let small = min(GRASS_PETAL / max(covers, 1e-6), 1.0);
    return min(many * small * small, 0.25 * blades);
}
fn grass_most_flowers(soil: vec3<f32>) -> f32 {
    return min(soil.z, 0.25 * grass.dense * soil.y) * grass.side * grass.side;
}

// What one tile wants of a picture: nothing where no grass grows, nobody sees any or it is too far off.
struct GrassWish { middle: vec3<f32>, round: f32, away: f32, blades: f32, flowers: f32 }

fn grass_wish(block: GrassBlock, tile: vec2<i32>) -> GrassWish {
    var wish = GrassWish(vec3(0.0), 0.0, 0.0, 0.0, 0.0);
    let low = vec2<f32>(tile) * grass.cells;
    if any(low >= ground.size) { return wish; }
    let grown = grass_grown(low, block.square);
    if grown.x <= 0.0 { return wish; }
    let under = grass_ground(low + 0.5 * grass.cells, block.square);
    let across = ground.origin + (low + 0.5 * grass.cells) * ground.cell;
    let ground_there = vec3(across.x, under.height, across.y);
    // Half its diagonal, longer up a slope, and the grass itself, which may lean out of it.
    let tall = GRASS_TALLEST * grown.x;
    wish.middle = ground_there + vec3(0.0, 0.5 * tall, 0.0);
    wish.round = 0.72 * grass.side / max(under.normal.y, 0.35) + 1.12 * tall;
    if !grass_seen(wish.middle, wish.round) { return wish; }
    // No blade of it stands nearer than this.
    let half = 0.5 * grass.side + GRASS_CROWDS;
    let rise = half * (abs(under.normal.x) + abs(under.normal.z)) / max(under.normal.y, 0.35);
    wish.away = length(max(abs(grass.eye - ground_there) - vec3(half, rise + 0.25 * grass.side, half), vec3(0.0)));
    if wish.away >= grass.reach { return wish; }
    wish.blades = min(grass_dense(wish.away, grass) * grass.side * grass.side * grown.y, 63.0 * 64.0);
    wish.flowers = grass_flowers(grass_most_flowers(grown), wish.blades, wish.away * grass.pixel);
    return wish;
}

fn grass_phase(tile: vec2<i32>) -> f32 { return grass_mixed(tile, 4097u).x; }

@compute @workgroup_size(8, 8) fn grass_wishes(@builtin(workgroup_id) group: vec3<u32>,
    @builtin(local_invocation_id) local: vec3<u32>) {
    let block = blocks[group.x];
    let tile = block.first + vec2<i32>(local.xy);
    let wish = grass_wish(block, tile);
    if wish.blades <= 0.0 { return; }
    let ring = grass_ring(wish.away);
    atomicAdd(&tally.tiles[ring], 1u);
    atomicAdd(&tally.blades[ring], u32(ceil(wish.blades)));
    let flowers = ceil(wish.flowers - grass_phase(tile));
    if flowers > 0.0 { atomicAdd(&tally.flowers[ring], u32(flowers)); }
}

@compute @workgroup_size(8, 8) fn grass_tiles(@builtin(workgroup_id) group: vec3<u32>,
    @builtin(local_invocation_id) local: vec3<u32>) {
    let block = blocks[group.x];
    let wish = grass_wish(block, block.first + vec2<i32>(local.xy));
    if wish.blades <= 0.0 || wish.away >= tally.fit.reach { return; }
    var parts = vec2(0u);
    for (var index = 0u; index < min(grass.parted, GRASS_WALKS); index++) {
        let walk = among.walks[index];
        let line = walk.end - walk.start;
        let along = saturate(dot(wish.middle.xz - walk.start, line) / max(dot(line, line), 1e-6));
        if distance(wish.middle.xz, walk.start + line * along) < walk.wide + wish.round {
            parts[index >> 5u] |= 1u << (index & 31u);
        }
    }
    let count = u32(ceil(wish.blades * tally.fit.blades / f32(GRASS_BUNCH)));
    for (var bunch = 0u; bunch < count; bunch++) {
        let place = atomicAdd(&jobs.count, 1u);
        if place < arrayLength(&asked) {
            let places = group.x | (local.x << 16u) | (local.y << 19u) | (bunch << 22u);
            asked[place] = GrassBunch(places, 0u, parts);
        }
    }
}

struct GrassSoil { id: u32, share: f32 }

// The soil that one blade stands on, by how much there is of each, and how much of all of it grows.
fn grass_soil(under: GrassGround, square: GroundPatch, pick: f32) -> GrassSoil {
    let east = under.part.x > under.part.y;
    let middle = under.cell + select(vec2(0, 1), vec2(1, 0), east);
    let corners = array<vec2<i32>, 3>(under.cell, middle, under.cell + vec2(1));
    let shares = vec3(1.0 - max(under.part.x, under.part.y), abs(under.part.x - under.part.y),
        min(under.part.x, under.part.y));
    var found = GrassSoil(255u, 0.0);
    var grown = 0.0;
    var passed = 0.0;
    var ids: array<u32, 6>;
    var held: array<f32, 6>;
    for (var corner = 0; corner < 3; corner++) {
        let mixed = textureLoad(ground_near, corners[corner], square.picture.x, 0).r;
        let less = f32((mixed >> 16u) & 255u) / 255.0;
        ids[corner] = mixed & 255u;
        held[corner] = shares[corner] * (1.0 - less);
        ids[corner + 3] = (mixed >> 8u) & 255u;
        held[corner + 3] = shares[corner] * less;
    }
    for (var index = 0; index < 6; index++) {
        if ground_soils[min(ids[index], 127u)].grows.x > 0.0 { grown += held[index]; }
    }
    for (var index = 0; index < 6; index++) {
        if ground_soils[min(ids[index], 127u)].grows.x <= 0.0 { continue; }
        passed += held[index];
        if passed >= pick * grown { found.id = ids[index]; break; }
    }
    found.share = grown;
    return found;
}

// How walkers lean a blade: away from the way they went, and along it.
fn grass_parted(at: vec3<f32>, parts: vec2<u32>) -> vec3<f32> {
    var lean = vec2(0.0);
    var most = 0.0;
    var rest = parts;
    while any(rest != vec2(0u)) {
        let half = select(1u, 0u, rest.x != 0u);
        let index = firstTrailingBit(rest[half]);
        rest[half] &= rest[half] - 1u;
        let walk = among.walks[index + 32u * half];
        let line = walk.end - walk.start;
        let along = saturate(dot(at.xz - walk.start, line) / max(dot(line, line), 1e-6));
        let aside = at.xz - walk.start - line * along;
        let far = length(aside) / walk.wide;
        if far >= 1.0 || abs(walk.height - at.y) > 1.2 { continue; }
        let pressed = mix(walk.left.x, walk.left.y, along) * (1.0 - far * far);
        lean += (aside / max(length(aside), 1e-3) + 0.5 * line / max(length(line), 0.05)) * pressed;
        most = max(most, pressed);
    }
    let push = length(lean);
    return vec3(lean / max(push, 1e-3) * min(push, 1.0) * 1.45, most);
}

fn grass_bound(lean: vec2<f32>) -> vec2<f32> {
    let far = length(lean);
    return lean / max(far, 1e-4) * (1.65 * far / (far + 0.55)) * step(1e-4, far) * 1.25;
}

const GRASS_FIRST = array<u32, 6>(GRASS_FIRST_0, GRASS_FIRST_1, GRASS_FIRST_2, GRASS_FIRST_3, GRASS_FIRST_4, GRASS_FIRST_5);
const GRASS_ROOM = array<u32, 6>(u32(GRASS_ROOM_0), u32(GRASS_ROOM_1), u32(GRASS_ROOM_2), u32(GRASS_ROOM_3), u32(GRASS_ROOM_4), u32(GRASS_ROOM_5));

// Put a blade or a flower among those of its kind, for which there is room.
fn grass_keep(kind: u32, blade: GrassBlade) {
    let index = atomicAdd(&settled.kept[kind], 1u);
    if index < GRASS_ROOM[kind] { blades[GRASS_FIRST[kind] + index] = blade; }
}

@compute @workgroup_size(64) fn grass_blades(@builtin(workgroup_id) group: vec3<u32>,
    @builtin(local_invocation_index) local: u32) {
    if group.x >= arrayLength(&bunches) { return; }
    let bunch = bunches[group.x];
    let block = blocks[bunch.places & 65535u];
    let tile = block.first + vec2<i32>(vec2((bunch.places >> 16u) & 7u, (bunch.places >> 19u) & 7u));
    let rank = (bunch.places >> 22u) * GRASS_BUNCH + local;
    let fit = settled.fit;
    let shift = grass_mixed(tile, 0u);
    var place = fract(vec2(f32(rank * 3242174889u), f32(rank * 2447445414u)) / 4294967296.0 + shift);
    let own = vec4(grass_mixed(tile, rank * 2u + 1u), grass_mixed(tile, rank * 2u + 2u));
    // Tufts: blades crowd to the nearest of many middles, which gives them a height and a way to
    // face as well.
    let metres = (vec2<f32>(tile) + place) * grass.side;
    let tufts = metres / 0.42;
    var nearest = 9.0;
    var tuft = vec2(0);
    var middle = vec2(0.0);
    for (var index = 0; index < 9; index++) {
        let cell = vec2<i32>(floor(tufts)) + vec2(index % 3, index / 3) - 1;
        let at = vec2<f32>(cell) + 0.15 + 0.7 * grass_mixed(cell, 77u);
        let far = distance(at, tufts);
        if far < nearest { nearest = far; tuft = cell; middle = at; }
    }
    let shape = vec4(grass_mixed(tuft, 78u), grass_mixed(tuft, 79u));
    let moved = clamp((middle - tufts) * 0.42 * 0.35, vec2(-GRASS_CROWDS), vec2(GRASS_CROWDS)) / grass.side;
    let page = vec2<f32>(block.square.corners.zw);
    let at = clamp((vec2<f32>(tile) + place + moved) * grass.cells, page,
        min(page + 64.0, ground.size) - 1e-2);
    let under = grass_ground(at, block.square);
    let across = ground.origin + at * ground.cell;
    let root = vec3(across.x, under.height, across.y);
    let away = distance(root, grass.eye);
    let soil = grass_soil(under, block.square, own.w);
    if soil.share <= 0.02 { return; }
    let kind = ground_soils[soil.id];
    // It thins out toward another soil and up a steep face, and is shorter there.
    let level = smoothstep(0.62, 0.80, under.normal.y);
    let here = ground_stands(soil.share) * level;
    let wanted = grass_dense(away, grass) * fit.blades * grass.side * grass.side * kind.grows.y * here;
    let comes = saturate((wanted - f32(rank)) / max(0.4 * wanted, 1.0));
    if comes <= 0.0 { return; }
    let place_here = GroundPlace(root, under.normal, vec3(0.25, 0.0, 0.0), vec3(0.0, 0.0, 0.25));
    let vary = ground_vary(place_here, kind.varies.x, 1.0, 0.0, 1.0);
    // Hollows and dry banks: taller here, shorter there, in the same blotches as its colour.
    let light = dot(vary.tint, vec3(0.333)) / (1.0 + 0.85 * vary.tufts);
    let patches = clamp(1.65 - 0.75 * light, 0.55, 1.35) * (1.0 + 0.4 * vary.tufts);
    let near_eye = smoothstep(0.12, 0.45, away);
    // One place in four holds a flower for as long as there are any, so they are the last to go. Each
    // tile begins its count elsewhere, or where they are few it would have one in every tile or none.
    let covers = away * grass.pixel;
    let many = grass_most_flowers(kind.grows.xyw * vec3(1.0, 1.0, saturate(1.6 * shape.w + 0.2)));
    let number = f32(rank >> 2u) + grass_phase(tile);
    let flower = (rank & 3u) == 0u && number < many;
    let stands = grass_stands(away, fit.reach);
    let grown = min(select(1.0, 1.2, flower) * (0.55 + 0.6 * own.x) * (0.72 + 0.5 * shape.x) * patches, GRASS_TALLEST);
    let free = kind.grows.x * grown * mix(0.45, 1.0, here) * comes * (2.0 - comes) * stands * near_eye;
    if free < 0.012 || !grass_seen(root + vec3(0.0, 0.5 * free, 0.0), free) { return; }
    // Nothing grows up through a floor or a wall.
    var height = free;
    for (var index = 0u; index < block.pieces.y; index++) {
        height = min(height, grass_under(root, height, among.pieces[block.pieces.x + index]));
    }
    if height < 0.012 { return; }
    let turn = GRASS_TURN * (shape.y + (own.y - 0.5) * 0.75);
    let faces = vec2(cos(turn), sin(turn));
    // A blade that nobody bends still leans a little out of its tuft, the more the taller it is.
    let limp = clamp(0.55 + height, 0.6, 1.3) * mix(1.15, 0.75, kind.grows.z) * select(1.0, 0.6, flower);
    let still = faces * (0.16 + 0.5 * own.z * own.z + 0.25 * shape.z) * limp
        + (metres - middle * 0.42) * 0.7;
    let trodden = grass_parted(root, bunch.parts);
    let now = grass_bound(still + grass_blown(root.xz, grass.now, own, limp)) * (1.0 - trodden.z)
        + trodden.xy;
    let before = grass_bound(still + grass_blown(root.xz, grass.before, own, limp)) * (1.0 - trodden.z)
        + trodden.xy;
    // Never thinner than a pixel. The fewer there are, the wider each is, and the more of its light is
    // that of the whole meadow, as it is on the ground which shows between them (`forward.wgsl`).
    let wider = grass.wider * pow(fit.blades, -0.6);
    let far = 1.0 - (1.0 - grass_far(away, grass.reach)) * pow(max(wider, 1.0), -0.67);
    let spread = pow(max(away / grass.near, 1.0), 0.75);
    let wide = max(select(0.0062, 0.0037, flower) * wider * spread * (0.75 + 0.5 * own.w) * sqrt(kind.grows.x / 0.35),
        covers * mix(1.0, 1.35, far));
    // Some have died, more of them where it is dry, and each tuft has a green of its own.
    let died = kind.grows.z * (0.5 + shape.w);
    let dead = mix(step(own.y, died), saturate(died), smoothstep(5.0, 30.0, away));
    let own_green = kind.leaf.rgb * (0.74 + 0.52 * shape.w) * mix(vec3(0.86, 1.0, 0.95), vec3(1.18, 1.0, 0.92), own.x);
    var colour = mix(own_green, GROUND_STRAW * (0.8 + 0.4 * own.x), dead * 0.85) * vary.tint;
    if flower { colour = mix(own_green * 0.9 * vary.tint, colour, far); }
    // The taller it is on the screen, the more stretches it is drawn in.
    let tall = height / max(covers, 1e-6);
    let strips = vec3(tall > 70.0, tall > 22.0, tall > 7.0) & (vec3(away) < fit.strips);
    let size = select(select(select(3u, 2u, strips.z), 1u, strips.y), 0u, strips.x);
    let parts = grass.history << 8u;
    var blade = GrassBlade(root.x, root.y, root.z,
        pack2x16float(vec2(height, wide)), pack2x16snorm(faces),
        pack2x16float(now), pack2x16float(before),
        pack4x8unorm(vec4(sqrt(saturate(colour)), far)),
        pack4x8snorm(vec4(under.normal.xz, kind.grows.z, own.x)), parts | array<u32, 4>(5u, 3u, 2u, 1u)[size]);
    grass_keep(size, blade);
    let count = grass_flowers(many * here, wanted, covers) * fit.flowers;
    if !flower || number >= count || height < free { return; }
    // The last two in five of them grow from nothing. Together they cover what all there are would.
    let opens = saturate((1.0 - number / count) / 0.4);
    let round = GRASS_PETAL * (0.8 + 0.4 * own.w) * sqrt(many * here / (0.8 * count) * opens
        * (1.0 - 0.85 * smoothstep(0.45, 1.0, away / fit.reach))) * stands;
    let petals = round > 2.2 * covers && away < fit.petals;
    blade.size = pack2x16float(vec2(height, round));
    blade.colour = pack4x8unorm(vec4(sqrt(saturate(kind.petals.rgb * (0.62 + 0.2 * own.x))), 0.0));
    blade.parts = parts | select(1u, 6u, petals);
    grass_keep(select(5u, 4u, petals), blade);
}
