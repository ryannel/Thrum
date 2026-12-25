// Which blades of grass a picture draws. Every tile of ground has the same endless list of places,
// spread evenly however many of them are taken, and a tile takes as many as its distance asks for. A
// blade begins as nothing where its tile first asks for it, so none comes or goes at once.
@group(0) @binding(0) var<uniform> grass: GrassFrame;
struct GrassBlock { square: GroundPatch, first: vec2<i32>, pad: vec2<i32> }
@group(0) @binding(1) var<storage, read> blocks: array<GrassBlock>;
@group(0) @binding(2) var<storage, read> walks: array<GrassWalk>;

struct GrassJobs { count: atomic<u32>, y: u32, z: u32, lost: u32 }
@group(2) @binding(0) var<storage, read_write> jobs: GrassJobs;
@group(2) @binding(1) var<storage, read_write> asked: array<vec2<u32>>;

@group(3) @binding(0) var<storage, read> bunches: array<vec2<u32>>;
@group(3) @binding(1) var<storage, read_write> counts: array<atomic<u32>, 8>;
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

// Whether any soil round a tile grows grass, and how tall the tallest is.
fn grass_tallest(at: vec2<f32>, square: GroundPatch) -> f32 {
    let local = at - vec2<f32>(square.corners.zw);
    let low = clamp(vec2<i32>(floor(local + 1e-3)), vec2(0), vec2(64));
    let high = clamp(vec2<i32>(ceil(local + grass.cells - 1e-3)), vec2(0), vec2(64));
    var tallest = 0.0;
    for (var z = low.y; z <= high.y; z++) {
        for (var x = low.x; x <= high.x; x++) {
            let corner = textureLoad(ground_near, vec2(x, z), square.picture.x, 0).r;
            tallest = max(tallest, max(ground_soils[corner & 255u].grows.x,
                select(0.0, ground_soils[(corner >> 8u) & 255u].grows.x, (corner >> 16u) > 0u)));
        }
    }
    return tallest;
}

@compute @workgroup_size(8, 8) fn grass_tiles(@builtin(workgroup_id) group: vec3<u32>,
    @builtin(local_invocation_id) local: vec3<u32>) {
    let block = blocks[group.x];
    let tile = block.first + vec2<i32>(local.xy);
    let low = vec2<f32>(tile) * grass.cells;
    if any(low >= ground.size) { return; }
    let tallest = grass_tallest(low, block.square);
    if tallest <= 0.0 { return; }
    let under = grass_ground(low + 0.5 * grass.cells, block.square);
    let across = ground.origin + (low + 0.5 * grass.cells) * ground.cell;
    let middle = vec3(across.x, under.height + 0.5 * tallest, across.y);
    // Half its diagonal, longer up a slope, and the grass itself, which may lean out of it.
    let round = 0.72 * grass.side / max(under.normal.y, 0.35) + 1.1 * tallest;
    if !grass_seen(middle, round) { return; }
    let away = max(distance(middle, grass.eye) - round, 0.0);
    if away >= grass.reach { return; }
    let wanted = grass_dense(away, grass) * grass.side * grass.side;
    var parts = 0u;
    for (var index = 0u; index < min(grass.parted, 32u); index++) {
        let walk = walks[index];
        let line = walk.end - walk.start;
        let along = saturate(dot(middle.xz - walk.start, line) / max(dot(line, line), 1e-6));
        if distance(middle.xz, walk.start + line * along) < walk.wide + round { parts |= 1u << index; }
    }
    for (var bunch = 0u; bunch < min(u32(ceil(wanted / f32(GRASS_BUNCH))), 63u); bunch++) {
        let place = atomicAdd(&jobs.count, 1u);
        if place < arrayLength(&asked) {
            asked[place] = vec2(group.x | (local.x << 16u) | (local.y << 19u) | (bunch << 22u), parts);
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
fn grass_parted(at: vec3<f32>, parts: u32) -> vec3<f32> {
    var lean = vec2(0.0);
    var most = 0.0;
    var rest = parts;
    while rest != 0u {
        let index = firstTrailingBit(rest);
        rest &= rest - 1u;
        let walk = walks[index];
        let line = walk.end - walk.start;
        let along = saturate(dot(at.xz - walk.start, line) / max(dot(line, line), 1e-6));
        let aside = at.xz - walk.start - line * along;
        let far = length(aside) / walk.wide;
        if far >= 1.0 || abs(walk.height - at.y) > 1.2 { continue; }
        let pressed = walk.left * (1.0 - far * far);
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

const GRASS_FIRST = array<u32, 5>(GRASS_FIRST_0, GRASS_FIRST_1, GRASS_FIRST_2, GRASS_FIRST_3, GRASS_FIRST_4);
const GRASS_ROOM = array<u32, 5>(GRASS_ROOM_0, GRASS_ROOM_1, GRASS_ROOM_2, GRASS_ROOM_3, GRASS_ROOM_4);

// Keep a blade among those of its size. Where there is no more room it is drawn a little plainer.
fn grass_keep(tall: f32, blade: GrassBlade) {
    var kept = blade;
    for (var size = select(select(select(3u, 2u, tall > 7.0), 1u, tall > 22.0), 0u, tall > 70.0); size < 4u; size++) {
        let index = atomicAdd(&counts[size], 1u);
        if index < GRASS_ROOM[size] {
            kept.parts |= array<u32, 4>(5u, 3u, 2u, 1u)[size];
            blades[GRASS_FIRST[size] + index] = kept;
            return;
        }
    }
}

@compute @workgroup_size(64) fn grass_blades(@builtin(workgroup_id) group: vec3<u32>,
    @builtin(local_invocation_index) local: u32) {
    if group.x >= arrayLength(&bunches) { return; }
    let bunch = bunches[group.x];
    let block = blocks[bunch.x & 65535u];
    let tile = block.first + vec2<i32>(vec2((bunch.x >> 16u) & 7u, (bunch.x >> 19u) & 7u));
    let rank = (bunch.x >> 22u) * GRASS_BUNCH + local;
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
    let moved = (middle - tufts) * 0.42 * 0.35 / grass.side;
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
    let wanted = grass_dense(away, grass) * grass.side * grass.side * kind.grows.y * here;
    let comes = saturate((wanted - f32(rank)) / max(0.4 * wanted, 1.0));
    if comes <= 0.0 { return; }
    let place_here = GroundPlace(root, under.normal, vec3(0.25, 0.0, 0.0), vec3(0.0, 0.0, 0.25));
    let vary = ground_vary(place_here, kind.varies.x, 1.0, 0.0, 1.0);
    // Hollows and dry banks: taller here, shorter there, in the same blotches as its colour.
    let light = dot(vary.tint, vec3(0.333)) / (1.0 + 0.85 * vary.tufts);
    let patches = clamp(1.65 - 0.75 * light, 0.55, 1.35) * (1.0 + 0.4 * vary.tufts);
    let near_eye = smoothstep(0.12, 0.45, away);
    // The first places of a tile hold its flowers, one in four, so that they are the last to go.
    let blooms = kind.grows.w * grass.side * grass.side * saturate(1.6 * shape.w + 0.2);
    let flower = rank % 4u == 0u && f32(rank) < 4.0 * blooms;
    let height = select(1.0, 1.2, flower) * kind.grows.x * (0.55 + 0.6 * own.x) * (0.72 + 0.5 * shape.x) * patches
        * mix(0.45, 1.0, here) * comes * (2.0 - comes) * grass_stands(away, grass.reach) * near_eye;
    if height < 0.012 { return; }
    if !grass_seen(root + vec3(0.0, 0.5 * height, 0.0), height) { return; }
    let turn = GRASS_TURN * (shape.y + (own.y - 0.5) * 0.75);
    let faces = vec2(cos(turn), sin(turn));
    // A blade that nobody bends still leans a little out of its tuft, the more the taller it is.
    let limp = clamp(0.55 + height, 0.6, 1.3) * mix(1.15, 0.75, kind.grows.z) * select(1.0, 0.6, flower);
    let still = faces * (0.16 + 0.5 * own.z * own.z + 0.25 * shape.z) * limp
        + (metres - middle * 0.42) * 0.7;
    let trodden = grass_parted(root, bunch.y);
    let now = grass_bound(still + grass_blown(root.xz, grass.now, own, limp)) * (1.0 - trodden.z)
        + trodden.xy;
    let before = grass_bound(still + grass_blown(root.xz, grass.before, own, limp)) * (1.0 - trodden.z)
        + trodden.xy;
    // Never thinner than a pixel. The fewer there are, the wider each is, and the more of its light is
    // that of the whole meadow, as it is on the ground which shows between them (`forward.wgsl`).
    let far = 1.0 - (1.0 - grass_far(away, grass.reach)) * pow(max(grass.wider, 1.0), -0.67);
    let covers = away * grass.pixel;
    var wide = max(0.0062 * grass.wider * (0.75 + 0.5 * own.w) * sqrt(kind.grows.x / 0.35), covers * mix(1.0, 1.35, far));
    // Some have died, more of them where it is dry, and each tuft has a green of its own.
    let died = kind.grows.z * (0.5 + shape.w);
    let dead = mix(step(own.y, died), saturate(died), smoothstep(5.0, 30.0, away));
    let own_green = kind.leaf.rgb * (0.74 + 0.52 * shape.w) * mix(vec3(0.86, 1.0, 0.95), vec3(1.18, 1.0, 0.92), own.x);
    var colour = mix(own_green, GROUND_STRAW * (0.8 + 0.4 * own.x), dead * 0.85) * vary.tint;
    if flower { wide *= 0.6; colour = own_green * 0.9 * vary.tint; }
    let tall = height / max(covers, 1e-6);
    var blade = GrassBlade(root.x, root.y, root.z,
        pack2x16float(vec2(height, wide)), pack2x16snorm(faces),
        pack2x16float(now), pack2x16float(before),
        pack4x8unorm(vec4(sqrt(saturate(colour)), far)),
        pack4x8snorm(vec4(under.normal.xz, kind.grows.z, own.x)), grass.history << 8u);
    grass_keep(tall, blade);
    if flower {
        let index = atomicAdd(&counts[4], 1u);
        if index >= GRASS_ROOM[4] { return; }
        blade.size = pack2x16float(vec2(height, max(0.017 * (0.8 + 0.4 * own.w), covers * 0.9)
            * grass_stands(away, grass.reach)));
        blade.colour = pack4x8unorm(vec4(sqrt(saturate(kind.petals.rgb * (0.62 + 0.2 * own.x))), 0.0));
        blades[GRASS_FIRST[4] + index] = blade;
    }
}
