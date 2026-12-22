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

fn displaced_water_vertex(vertex: vec4<f32>, index: u32, track_history: bool) -> VertexOut {
    let sea=vertex.w==0.0;
    let body=u32(vertex.w);
    let anchor=select(vec2(0.0),floor(view.camera_xyz_time.xz),sea);
    var rest=anchor+vertex.xy;
