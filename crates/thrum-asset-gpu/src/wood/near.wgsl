// The model itself, after the scene's source, bend.wgsl and a model's own material.

struct WoodOutput {
    @builtin(position) @invariant position: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) open: f32,
    @location(2) normal: vec3<f32>,
    @location(3) world_position: vec3<f32>,
    @location(4) clip_delta: vec4<f32>,
    @location(5) @interpolate(flat) history_valid: u32,
    @location(6) current_clip: vec4<f32>,
    @location(7) @interpolate(flat) tint: vec3<f32>,
    @location(8) @interpolate(flat) plant_cover: vec2<f32>,
}

fn wood_octahedral(e: vec2<f32>) -> vec3<f32> {
    var n = vec3(e, 1.0 - abs(e.x) - abs(e.y));
    let t = max(-n.z, 0.0);
    n.x += select(t, -t, n.x >= 0.0);
    n.y += select(t, -t, n.y >= 0.0);
    return normalize(n);
}

// A direction square to a surface of the plant, whatever the file is stretched by.
fn wood_faces(normal: vec3<f32>, plant: WoodPlant) -> vec3<f32> {
    let a = cross(plant.own_y.xyz, plant.own_z.xyz);
    let b = cross(plant.own_z.xyz, plant.own_x.xyz);
    let c = cross(plant.own_x.xyz, plant.own_y.xyz);
    let side = select(-1.0, 1.0, dot(plant.own_x.xyz, a) >= 0.0);
    return normalize(vec3(dot(a, normal), dot(b, normal), dot(c, normal)) * side);
}

@vertex fn wood_vertex(@location(0) position: vec3<f32>, @location(1) normal: vec2<f32>,
                       @location(2) uv: vec2<f32>, plant: WoodPlant) -> WoodOutput {
    let at = wood_own(position, plant);
    let world = wood_stands(at, plant, plant.lean.xy, plant.turn.z);
    var output: WoodOutput;
    output.position = view.view_proj * vec4(world, 1.0);
    output.current_clip = view.unjittered_view_proj * vec4(world, 1.0);
    output.world_position = world;
    output.normal = wood_turned(wood_faces(wood_octahedral(normal), plant), plant.turn.xy);
    output.uv = uv;
    output.open = wood_open(at, plant.size);
    output.tint = wood_tint(plant.more.z);
    output.plant_cover = unpack2x16unorm(plant.more.x);
    output.history_valid = plant.more.y;
    if plant.more.y != 0u {
        let before = wood_stands(at, plant, plant.lean.zw, plant.turn.w);
        output.clip_delta = view.previous_view_proj * vec4(before, 1.0) - output.current_clip;
    }
    return output;
}

// Leaves are lit as the crown is round them, and one that is seen from its edge shows its light and not
// a sheen of the sky as a level sheet would.
fn wood_leaf_normal(normal: vec3<f32>, at: vec3<f32>, leaf: f32) -> vec3<f32> {
    let toward = normalize(view.camera_xyz_time.xyz - at);
    let short = max(0.4 - dot(normal, toward), 0.0) * leaf;
    return normalize(normal + toward * short);
}

// Another place in the noise for each of the pictures that are laid over one another, whose mean is then
// soft, and the same where there is only one.
fn wood_noise_at(pixel: vec2<f32>) -> vec2<f32> {
    return pixel + floor(5.588238 * f32(view.jitter_phase % 64u));
}

// Whether a pixel is not among those that a plant has as its model, or as its card.
fn wood_leaves_out(pixel: vec2<f32>, cover: vec2<f32>) -> bool {
    return plant_dissolved(wood_noise_at(pixel), cover);
}

// Set where the card of the same plant shows in the pixels that this one leaves.
override wood_thins: bool = false;
// A part with holes that is seen from both sides.
override wood_leaves: bool = false;

fn wood_plain(input: WoodOutput) -> VertexOutput {
    var output: VertexOutput;
    output.position = input.position;
    output.uv = input.uv;
    output.normal = input.normal;
    output.world_position = input.world_position;
    output.clip_delta = input.clip_delta;
    output.history_valid = input.history_valid;
    output.current_clip = input.current_clip;
    output.plant_cover = input.plant_cover;
    return wood_receives(output);
}

fn wood_shade(input: WoodOutput, plain: VertexOutput, receiver: ShadowReceiver, front_facing: bool,
              shadowed: bool) -> vec4<f32> {
    let surface = model_surface(plain);
    var material = surface.material;
    material.surface.x *= input.open;
    material.base = vec4(material.base.rgb * input.tint, material.base.a);
    var normal = surface.normal;
    if wood_leaves {
        surface_sheen = 0.2;
        let side = select(-1.0, 1.0, front_facing);
        normal = side * wood_leaf_normal(side * normal, plain.world_position, 1.0);
    }
    return shade_material(plain, receiver, front_facing, shadowed, material, normal);
}
