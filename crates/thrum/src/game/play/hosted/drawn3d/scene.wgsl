// What both of Draw3d's shaders read of the finished scene: its depth, and by it the light on its surfaces.
@group(2) @binding(0) var scene_depth: texture_depth_2d;

// How tall a pixel is as a part of the picture, and three spare numbers.
@group(3) @binding(2) var<uniform> picture: vec4<f32>;
@group(3) @binding(3) var sheet: texture_2d_array<f32>;
@group(3) @binding(4) var sheet_sampler: sampler;

const HALF_TURN: f32 = 3.14159265;

struct Output {
    @location(0) colour: vec4<f32>,
    // The motion takes the alpha that says how much of it to believe.
    @location(1) motion: vec4<f32>,
    @location(2) reactive: vec4<f32>,
}

fn u16_pair(packed: u32) -> vec2<f32> {
    return vec2(f32(packed & 0xffffu), f32(packed >> 16u));
}

fn depth_at(pixel: vec2<i32>) -> f32 {
    let last = vec2<i32>(view_aux.viewport_inv_viewport.xy) - 1;
    return textureLoad(scene_depth, clamp(pixel, vec2(0), last), 0);
}

// The world place that a pixel shows, and how far ahead of the eye it is. The sky is very far.
fn scene_place(pixel: vec2<i32>) -> vec4<f32> {
    let uv = (vec2<f32>(pixel) + 0.5) * view_aux.viewport_inv_viewport.zw;
    let h = view_aux.inverse_view_proj
        * vec4(uv * vec2(2.0, -2.0) + vec2(-1.0, 1.0), max(depth_at(pixel), 1e-9), 1.0);
    let far = 1.0 / max(h.w, 1e-7);
    return vec4(h.xyz * far, far);
}

// The step to a neighbour on the same surface: the nearer of the two sides.
fn step_on(pixel: vec2<i32>, here: vec3<f32>, way: vec2<i32>) -> vec3<f32> {
    let one = scene_place(pixel + way).xyz - here;
    let other = here - scene_place(pixel - way).xyz;
    return select(other, one, dot(one, one) < dot(other, other));
}

// As rough as the matte colours of a scene are, so that a mark in its ground's own colour does not show.
const MATTE: f32 = 0.85;

// How a mark of this colour looks on what a pixel shows, stored as the scene's own colour is. Its light is
// that of the surface itself, which the mark may lie a little over or under.
fn mark_colour(base: vec3<f32>, pixel: vec2<f32>, at: vec3<f32>, normal: vec3<f32>,
    step_x: vec3<f32>, step_y: vec3<f32>) -> vec3<f32> {
    return late_surface(base, MATTE, vec4(pixel, depth_at(vec2<i32>(pixel)), 1.0), at, normal, step_x, step_y);
}

// How bright a thing must be to show as white, at what the eye is used to in this picture.
fn white() -> f32 {
    return scene_exposure.y;
}
