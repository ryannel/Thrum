    @location(3) current:vec4<f32>, @location(4) previous:vec4<f32>,
    @location(5) @interpolate(flat) body:u32,
    @location(6) surf_weight:f32,
    @location(7) surf_normal_variance:vec4<f32>,
    @location(8) breaking_face_weight:f32,
    @location(9) crest_map:vec3<f32>,
    @location(10) crest_slope:vec2<f32>,
    @location(11) before_lens:vec3<f32>,
    @location(12) rest_tangent_x:vec3<f32>,
    @location(13) rest_tangent_z:vec3<f32>,
    @location(14) exit_plane:vec4<f32>,
}

struct SeaFrame {
    basis:mat3x3<f32>,
    label:vec3<f32>,
}
fn sea_surf_frame(index:u32, local:vec2<f32>, spacing:f32)->SeaFrame {
    // Neighbours stay inside this ring's full grid. Its inner hole skips
    // indices only, so the cache also holds the nodes either side of the seam.
    let grid_radius = sea_grid_radius(spacing);
    let row = 2u*grid_radius+1u;
    let radius = ring_edge(spacing,water.long_covariance[4].w>0.0);
    let left = select(1u, 0u, local.x <= -radius);
    let right = select(1u, 0u, local.x >= radius);
    let below = select(1u, 0u, local.y <= -radius);
    let above = select(1u, 0u, local.y >= radius);
    let x0 = surf_current(index-left);
    let x1 = surf_current(index+right);
    let z0 = surf_current(index-row*below);
    let z1 = surf_current(index+row*above);
    if min(min(x0.w, x1.w), min(z0.w, z1.w)) < 0.5 { return SeaFrame(); }
    let u = x1.xyz-x0.xyz+vec3(spacing*f32(left+right), 0.0, 0.0);
    let v = z1.xyz-z0.xyz+vec3(0.0, 0.0, spacing*f32(below+above));
    let normal = cross(v, u);
    let dx=spacing*f32(left+right);
    let dz=spacing*f32(below+above);
    let basis=mat3x3(u/dx,normal/max(length(normal),1e-20),v/dz);
    var label=vec3(0.0);
    if PLUNGING_SURF {
        label=vec3(surf_drift(index),
            (surf_drift(index+right)-surf_drift(index-left))/dx,
            (surf_drift(index+row*above)-surf_drift(index-row*below))/dz);
    }
    return SeaFrame(basis,label);
}

fn displaced_water_vertex(vertex: vec4<f32>, index: u32, track_history: bool) -> VertexOut {
    let sea=vertex.w==0.0;
    let body=u32(vertex.w);
    let anchor=select(vec2(0.0),floor(view.camera_xyz_time.xz),sea);
    var rest=anchor+vertex.xy;
