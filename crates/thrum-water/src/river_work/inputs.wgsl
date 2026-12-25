const RIVER_LENS = true;
struct VertexOut {
    @builtin(position) clip: vec4f,
    @location(0) rest: vec2f,
    @location(1) world: vec3f,
    @location(2) river: vec2f,
    @location(3) @interpolate(flat) body: u32,
    @location(4) surf_weight: f32,
}
struct View { view_proj: mat4x4f, viewport_inv_viewport: vec4f, camera_xyz_time: vec4f }
struct Water { long_covariance: array<vec4f, 6>, heights: vec4f }
struct Chart { layers: vec4u }
struct Map {
    bodies: array<Chart, 4>,
    flow_layers: array<vec4u, 4>,
    origin_spacing_margin: vec4f,
}
struct Cell { inside: bool, candidates: u32, heights: vec4f }
struct SurfaceRow {
    body: u32, owned: bool, level: f32, previous_level: f32, bed: f32, swash: f32, flow_gains: vec2f,
    current: vec2f,
}
struct Shaded { colour: vec4f, motion: vec2f, reactive: f32 }
var<private> view: View;
var<private> view_aux: View;
var<private> water: Water;
var<private> map: Map;
fn map_cell(p: vec2f) -> Cell { return Cell(); }
fn surface_body(id: u32) -> u32 { return id; }
fn surface_pixel(p: vec2f, id: u32) -> SurfaceRow { return SurfaceRow(); }
fn river_column_level(p: vec2f, s: f32, row: SurfaceRow, slack: f32) -> f32 { return row.level; }
fn river_refinement(p: vec2f, id: u32, s: f32) -> f32 { return 1.; }
fn gather_depth(p: vec2u) -> f32 { return 0.; }
fn river_submerged(p: vec2i) -> bool { return false; }
fn shade_water(v: VertexOut, row: SurfaceRow, a: bool, b: bool) -> Shaded { return Shaded(); }
