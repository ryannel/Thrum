// A plant of a wood, and how the wind bends it. Everything that draws one bends it here, so its
// shadow and the card that stands in for it far off go with it.

const WOOD_TURN: f32 = 6.28318530718;

struct WoodPlant {
    // Rows that take a point of the model's file to the plant, whose foot is at the origin.
    @location(3) own_x: vec4<f32>,
    @location(4) own_y: vec4<f32>,
    @location(5) own_z: vec4<f32>,
    // How high it reaches over its foot, how far from its middle line, its lowest point, and
    // whether it is a crown of leaves.
    @location(6) size: vec4<f32>,
    // Its foot in the world, and its scale.
    @location(7) place: vec4<f32>,
    // The cosine and sine it is turned by, and the moment now and in the picture before.
    @location(8) turn: vec4<f32>,
    // How far its top leans along x and z now and in the picture before, in metres.
    @location(9) lean: vec4<f32>,
    // Its share of the pixels (`plant_dissolve.wgsl`), 1 if the picture before had it, its own number,
    // and how hard its branches are shaken.
    @location(10) more: vec4<u32>,
}

fn wood_turned(p: vec3<f32>, turn: vec2<f32>) -> vec3<f32> {
    return vec3(turn.x * p.x + turn.y * p.z, p.y, turn.x * p.z - turn.y * p.x);
}

fn wood_unturned(p: vec3<f32>, turn: vec2<f32>) -> vec3<f32> {
    return wood_turned(p, vec2(turn.x, -turn.y));
}

// A point of the model's file on the plant.
fn wood_own(at: vec3<f32>, plant: WoodPlant) -> vec3<f32> {
    let point = vec4(at, 1.0);
    return vec3(dot(plant.own_x, point), dot(plant.own_y, point), dot(plant.own_z, point));
}

// How far a point this many metres over the foot goes with the lean of the top. The root is still.
fn wood_leans(over: f32, tall: f32, lean: vec2<f32>) -> vec3<f32> {
    let height = clamp(over / tall, 0.0, 1.2);
    let share = height * height;
    return vec3(lean.x * share, -0.66 * dot(lean, lean) / tall * share * height, lean.y * share);
}

// Branches nod, the more the farther out, and what is on them shakes.
fn wood_shaken(at: vec3<f32>, plant: WoodPlant, beat: f32) -> vec3<f32> {
    let force = bitcast<f32>(plant.more.w);
    if force <= 0.0 { return at; }
    let out = length(at.xz);
    let arm = min(out / plant.size.y, 1.0);
    let own = f32(plant.more.z & 1023u) / 1024.0;
    let round = dot(at.xz, vec2(0.71, 1.13)) / max(out, 0.05) + 2.2 * at.y / plant.size.x + own;
    let nod = sin(WOOD_TURN * fract(beat * 61.0 + round))
        + 0.5 * sin(WOOD_TURN * fract(beat * 97.0 + 1.7 * round + 0.3));
    let shake = sin(WOOD_TURN * fract(beat * 173.0 + dot(at, vec3(0.61, 0.83, 0.47)) + own));
    let step = force * arm * plant.size.x;
    return at + vec3(0.004 * shake, 0.013 * nod, -0.004 * shake) * step;
}

// Where a point of the plant is in the world.
fn wood_stands(at: vec3<f32>, plant: WoodPlant, lean: vec2<f32>, beat: f32) -> vec3<f32> {
    let from_foot = wood_turned(wood_shaken(at, plant, beat), plant.turn.xy) * plant.place.w;
    return plant.place.xyz + from_foot + wood_leans(from_foot.y, plant.size.x * plant.place.w, lean);
}

// No two plants of a sort are quite of one colour.
fn wood_tint(own: u32) -> vec3<f32> {
    let bright = f32((own >> 10u) & 255u) / 255.0 - 0.5;
    let warm = f32((own >> 18u) & 255u) / 255.0 - 0.5;
    return vec3(1.0 + 0.3 * bright + 0.22 * warm, 1.0 + 0.3 * bright, 1.0 + 0.3 * bright - 0.2 * warm);
}

// How much of the sky a point of a crown sees past the leaves round it.
fn wood_open(at: vec3<f32>, size: vec4<f32>) -> f32 {
    let tall = size.x - size.z;
    let from_middle = vec3(at.x / size.y, (at.y - size.z - 0.55 * tall) / (0.5 * tall), at.z / size.y);
    let open = mix(0.42, 1.0, smoothstep(0.2, 1.0, length(from_middle)))
        * mix(0.75, 1.0, smoothstep(-1.0, 0.4, from_middle.y));
    return mix(1.0, open, size.w);
}
