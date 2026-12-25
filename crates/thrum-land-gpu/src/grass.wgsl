// What grass is made of, for the programs that grow it, draw it and paint it on far ground.
struct GrassAir {
    // Metres a second along x and z, and how far that has carried the air, within one tile of it.
    wind: vec2<f32>,
    travel: vec2<f32>,
    // Seconds within GRASS_BEAT, for what swings by itself.
    beat: f32,
    a: f32,
    b: f32,
    c: f32,
}
struct GrassFrame {
    // This picture's camera, to leave out what it does not see.
    clip: mat4x4<f32>,
    eye: vec3<f32>,
    // Metres that a pixel covers one metre off.
    pixel: f32,
    now: GrassAir,
    before: GrassAir,
    // Three waves of gusts: whole cycles along x and along z in a tile, and its share.
    gusts: array<vec4<f32>, 3>,
    // Blades a square metre at the eye, how far off they begin to thin and by what power, and where
    // the last one stands.
    dense: f32,
    near: f32,
    thins: f32,
    reach: f32,
    // The side of a tile in cells of the land and in metres; how many part it; whether the last
    // picture had this grass.
    cells: f32,
    side: f32,
    parted: u32,
    history: u32,
    // How much wider each is where there are fewer of them than there might be.
    wider: f32,
    a: f32,
    b: f32,
    c: f32,
}
// Somebody who walks through it: a stretch of the way along x and z, how high the feet are, how wide
// they press it down, and how much of that is left at either end.
struct GrassWalk { start: vec2<f32>, end: vec2<f32>, height: f32, wide: f32, left: vec2<f32> }

// A piece of the level that stands among it: rows that bring a point of the world into the piece, which
// reaches from -1 to 1 each way there, and 1 for each way in which it is round.
struct GrassPiece { x: vec4<f32>, y: vec4<f32>, z: vec4<f32>, round: vec4<f32> }

struct GrassBlade {
    x: f32,
    y: f32,
    z: f32,
    // Its length and its width in metres.
    size: u32,
    // The way it faces.
    faces: u32,
    // How far its tip leans in this picture and in the last one, in radians along x and z.
    leans: u32,
    leant: u32,
    // The square root of its colour, and how much it is lit as grass seen from afar.
    colour: u32,
    // The ground's normal along x and z, how dry it is and a number of its own.
    ground: u32,
    // Its stretches from root to tip or a flower's petals, and whether the last picture had it.
    parts: u32,
}

const GRASS_BEAT: f32 = 64.0;
const GRASS_TILE: f32 = 1024.0;
const GRASS_TURN: f32 = 6.28318531;

// How much of its height grass has at a point far from the eye, and how much of the light there is
// that of a whole meadow.
fn grass_stands(away: f32, reach: f32) -> f32 { return 1.0 - smoothstep(0.62, 0.98, away / reach); }
fn grass_far(away: f32, reach: f32) -> f32 { return smoothstep(0.08, 0.70, away / reach); }

// How much of what is seen between the blades is meadow like them, and not the shade under them:
// nothing where they stand as thick as there is, and nearly all where few of them are left.
fn grass_fills(away: f32, near: f32, thins: f32) -> f32 {
    return 1.0 - pow(max(away / (1.4 * near), 1.0), -0.9 * thins);
}

// Blades a square metre so far from the eye.
fn grass_dense(away: f32, frame: GrassFrame) -> f32 {
    return frame.dense * pow(max(away / frame.near, 1.0), -frame.thins);
}
