// What both of Draw3d's shaders read of the scene: its view, its depth and its light.
struct ViewRecord {
    view_proj: mat4x4<f32>, previous_view_proj: mat4x4<f32>,
    camera_xyz_time: vec4<f32>, pre_exposure_inv_exposure_jitter: vec4<f32>,
    unjittered_view_proj: mat4x4<f32>, mip_bias: f32, jitter_phase: u32, padding: vec2<u32>,
}
struct ViewAuxRecord {
    inverse_view_proj: mat4x4<f32>, viewport_inv_viewport: vec4<f32>,
    near_far: vec4<f32>, time: vec4<f32>, flags: vec4<u32>, subrectangle: vec4<f32>,
}
@group(0) @binding(0) var<uniform> view: ViewRecord;
@group(0) @binding(1) var<uniform> view_aux: ViewAuxRecord;
@group(1) @binding(0) var scene_depth: texture_depth_2d;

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

// How bright a thing must be to show as white, at what the eye is used to in this picture.
fn white() -> f32 {
    return environment_exposure.y;
}

// The light that white paper with this normal gives here, from the sky and the Sun.
// It sees no more of the sky than its look says.
fn paper(at: vec3<f32>, normal: vec3<f32>, facing_sun: f32, look: u32) -> vec3<f32> {
    let open = f32((look >> 16u) & 255u) / 255.0;
    let sun = scene_sun(at) * (facing_sun * point_sun_visibility(at));
    return (environment_diffuse(normal) * open + sun) / HALF_TURN;
}
