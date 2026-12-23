// The prefixes used here are those of the scene's ViewRecord and ViewAuxRecord.
struct Camera {
    view_proj: mat4x4f,
    previous_view_proj: mat4x4f,
    camera_xyz_time: vec4f,
}
struct Viewport {
    inverse_view_proj: mat4x4f,
    viewport_inv_viewport: vec4f,
}
@group(0) @binding(0) var<uniform> view: Camera;
@group(0) @binding(1) var<uniform> view_aux: Viewport;

// One result per logical particle slot, in declared order. Both axes
// and the centre are in NDC. Zero coverage means no quad.
struct Lit {
    centre: vec3f,
    edge: u32,
    axes: vec4f,
    light: vec4f,
}
