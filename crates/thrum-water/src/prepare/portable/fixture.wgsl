// A single fragment asks the production bed lookup for light. Supply the
// scene inputs needed to compile both the compute and render stages.
const LENS_PLUNGING = false;
const USE_LENS_CEILING = true;
struct View { camera_xyz_time: vec4f }
struct Optics { downwelling_mirror: vec4f }
var<private> view: View;
var<private> optics: Optics;
fn environment_storage_scale() -> f32 { return 1.0; }
struct VertexOut { world: vec3f, rest: vec2f, surf_weight: f32, body: u32 }
fn displaced_water_vertex(v: vec4f, i: u32, t: bool) -> VertexOut { return VertexOut(); }
fn lens_river_data(a: VertexOut, b: VertexOut, c: VertexOut) -> vec4f { return vec4f(); }
fn lens_sheet_height(face: LensFace, w: vec3f, p: vec2f, r: vec2f, h: f32, old: f32) -> f32 { return h; }
struct Hit { distance: f32, point: vec3f, pixel: vec2u }
fn gather_at(uv: vec2f) -> Hit { return Hit(); }
fn registered_source(hit: Hit) -> bool { return false; }
fn gather_texel(p: vec2u) -> vec2i { return vec2i(p); }
@group(1) @binding(0) var gathered_radiance: texture_2d<f32>;

@fragment fn probe(@builtin(position) p: vec4f) -> @location(0) vec4f {
    return vec4f(gathered_bed_light(p.xyz, p.x), 1.0);
}
