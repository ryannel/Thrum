fn inside_hull(_world: vec3<f32>) -> bool {return false;}
const OPTICS_ENABLED: bool = false;
struct OpticalPaths {
    reflected: vec3<f32>,
    behind: vec3<f32>,
    transmission: vec3<f32>,
    edge_depth: f32,
    mirror_coverage: f32,
    mirror: i32,
}
fn sheet_extinction()->vec3<f32> {return vec3(0.0);}
fn sheet_transmission(metres:f32) -> vec3<f32> {return vec3(0.0);}
fn water_optical_paths(
    row: SurfaceRow, world: vec3<f32>, pixel: vec2<u32>, n: vec3<f32>, v: vec3<f32>,
    covariance: vec3<f32>, sky: vec3<f32>, fresnel: f32, hollow_surface: bool, _body_slot: u32, _bent_n: vec3f,
) -> OpticalPaths {
    return OpticalPaths(sky, vec3(0.0), vec3(0.0), -1.0, 0.0, -1);
}
