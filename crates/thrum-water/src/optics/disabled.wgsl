fn inside_hull(_world: vec3<f32>) -> bool {return false;}
const OPTICS_ENABLED: bool = false;
fn gather_depth(_pixel: vec2<u32>) -> f32 { return 0.0; }
struct OpticalPaths {
    reflected: vec3<f32>,
    behind: vec3<f32>,
    transmission: vec3<f32>,
    scatter: vec3<f32>,
    edge_depth: f32,
    mirror_coverage: f32,
    mirror: i32,
}
fn column_loss(downward: f32) -> vec3<f32> { return DEEP_EXTINCTION / downward + DEEP_DOWNWELLING; }
fn sheet_extinction()->vec3<f32> {return vec3(0.0);}
fn sheet_transmission(metres:f32) -> vec3<f32> {return vec3(0.0);}
fn water_optical_paths(
    row: SurfaceRow, world: vec3<f32>, pixel: vec2<u32>, n: vec3<f32>, v: vec3<f32>,
    covariance: vec3<f32>, sky: vec3<f32>, fresnel: f32, hollow_surface: bool, _body_slot: u32, _bent_n: vec3f,
) -> OpticalPaths {
    // An unbounded column has no bed return. It still loses incident
    // light between the interface and the scattering point.
    let downward = max(0.08, -refract(-v, n, 1.0 / 1.333).y);
    let scatter = column_scatter(DEEP_EXTINCTION, DEEP_DOWNWELLING, downward, vec3(0.), vec3(0.));
    return OpticalPaths(sky, vec3(0.0), vec3(0.0), scatter, -1.0, 0.0, -1);
}
