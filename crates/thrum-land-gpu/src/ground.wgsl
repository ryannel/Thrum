// The shape of the ground, for the picture and for every map of the Sun. `select.rs` works the same
// distances out. GROUND stands for the group each pass binds it to.
struct GroundFrame {
    // Where the land's first corner stands in the world, the side of a cell, and cells to the end
    // of the finest ring.
    origin: vec2<f32>,
    cell: f32,
    ring: f32,
    // The eye, in cells from the first corner; the lens; and whether the last picture had this ground.
    eye: vec2<f32>,
    lens: f32,
    history: u32,
    // Cells of the land, the level of its coarsest page, and how far into its ring a patch slides.
    size: vec2<f32>,
    top: u32,
    start: f32,
    // A height under all of it, where the walls along its edge end.
    floor: f32,
    // What a picture's grass is drawn by, and the ground between it. A stage may bind twelve records
    // like this one in Chrome and a scene has the rest, so soils and grass have none there.
    // For whose eye it was picked, and the metres that a pixel covers one metre off.
    grass_eye: vec3<f32>,
    grass_pixel: f32,
    // From how far off blades thin and by what power of it, and how much wider each is where there
    // are fewer of them than there might be.
    grass_near: f32,
    grass_thins: f32,
    grass_wider: f32,
    a: f32,
}
struct GroundCone { low: vec2<f32>, high: vec2<f32>, reach: f32, a: f32, b: f32, c: f32 }
@group(GROUND) @binding(0) var<uniform> ground: GroundFrame;
@group(GROUND) @binding(1) var<storage, read> ground_cones: array<GroundCone>;
@group(GROUND) @binding(2) var ground_heights: texture_2d_array<f32>;

struct GroundPatch {
    // Its first corner and its page's, in cells.
    @location(0) corners: vec4<i32>,
    // Its level, the page's place among the heights, and its first cone and their count.
    @location(1) shape: vec4<u32>,
    // The page's soils or picture, the coarser page's picture, how sharp both are, and the side of
    // the patch that a wall stands on: north, south, west or east.
    @location(2) picture: vec4<u32>,
}

struct GroundPoint {
    world: vec3<f32>,
    normal: vec3<f32>,
    // In cells from the page's first corner.
    local: vec2<f32>,
    // How far it has slid onto the coarser ground.
    slid: f32,
}

fn ground_slid(at: vec2<f32>, level: u32, first: u32, count: u32) -> f32 {
    if level >= ground.top { return 0.0; }
    var away = ground.lens * distance(at, ground.eye);
    for (var index = first; index < first + count; index++) {
        let cone = ground_cones[index];
        away = max(away, cone.reach - length(max(max(cone.low - at, at - cone.high), vec2(0.0))));
    }
    let ring = ground.ring * f32(1u << level);
    return saturate((away - ring * ground.start) / (ring * (1.0 - ground.start)));
}

fn ground_height(page: u32, texel: vec2<i32>) -> f32 {
    let along = i32(page % GROUND_ABREAST) * GROUND_SIDE;
    return textureLoad(ground_heights, texel + vec2(along, 0), page / GROUND_ABREAST, 0).r;
}

// Metres risen over a metre along x and along z, over `reach` heights on either side.
fn ground_rise(page: u32, texel: vec2<i32>, reach: i32, metres: f32) -> vec2<f32> {
    let east = ground_height(page, texel + vec2(reach, 0));
    let west = ground_height(page, texel - vec2(reach, 0));
    let south = ground_height(page, texel + vec2(0, reach));
    let north = ground_height(page, texel - vec2(0, reach));
    return vec2(east - west, south - north) / (2.0 * metres);
}

// Corners past the patch's own belong to a wall along one of its sides, first along the ground and
// then along the floor, left to right as somebody outside sees it.
const GROUND_CORNERS: u32 = 1089u;

fn ground_grid(index: u32, side: u32) -> vec2<i32> {
    if index < GROUND_CORNERS { return vec2<i32>(i32(index % 33u), i32(index / 33u)); }
    let along = i32((index - GROUND_CORNERS) % 33u);
    switch side {
        case 0u: { return vec2(32 - along, 0); }
        case 1u: { return vec2(along, 32); }
        case 2u: { return vec2(0, along); }
        default: { return vec2(32, 32 - along); }
    }
}

fn ground_point(index: u32, square: GroundPatch) -> GroundPoint {
    let grid = ground_grid(index, square.picture.w);
    let level = square.shape.x;
    let page = square.shape.y;
    let stride = i32(1u << level);
    let place = square.corners.xy + grid * stride;
    let slid = ground_slid(vec2<f32>(place), level, square.shape.z, square.shape.w);
    // An odd vertex slides onto the even one before it. Two are kept past the page's edge.
    let odd = grid & vec2(1);
    let texel = (place - square.corners.zw) / stride + vec2(2);
    let even = texel - odd;
    // At either end it is one of the two heights exactly, so a neighbour's vertex is the same one.
    var height = ground_height(page, texel);
    if slid > 0.0 && any(odd != vec2(0)) {
        let onto = ground_height(page, even);
        height = select(mix(height, onto, slid), onto, slid >= 1.0);
    }
    let at = min(vec2<f32>(place) - vec2<f32>(odd * stride) * slid, ground.size);
    let metres = f32(stride) * ground.cell;
    var rise = ground_rise(page, texel, 1, metres);
    if slid > 0.0 { rise = mix(rise, ground_rise(page, even, 2, 2.0 * metres), slid); }
    var point: GroundPoint;
    let across = ground.origin + at * ground.cell;
    point.world = vec3(across.x, height, across.y);
    point.normal = normalize(vec3(-rise.x, 1.0, -rise.y));
    point.local = at - vec2<f32>(square.corners.zw);
    point.slid = slid;
    if index >= GROUND_CORNERS {
        let out = f32(square.picture.w & 1u) * 2.0 - 1.0;
        point.normal = select(vec3(0.0, 0.0, out), vec3(out, 0.0, 0.0), square.picture.w >= 2u);
        if index >= GROUND_CORNERS + 33u { point.world.y = ground.floor; }
    }
    return point;
}
