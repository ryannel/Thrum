struct QueryMarkerVertex {
    @builtin(position) clip: vec4<f32>,
    @location(0) local: vec2<f32>,
    @location(1) @interpolate(flat) support: u32,
}
@group(2) @binding(10) var<uniform> marker_exposure: vec4<f32>;

@vertex fn query_marker_vertex(@builtin(vertex_index) i: u32,
    @location(0) position: vec3<f32>, @location(1) support: u32) -> QueryMarkerVertex {
    var clip = view.unjittered_view_proj * vec4(position, 1.0);
    let local = array(vec2(-1.0,-1.0), vec2(1.0,-1.0), vec2(-1.0,1.0),
        vec2(-1.0,1.0), vec2(1.0,-1.0), vec2(1.0,1.0))[i];
    clip = vec4(clip.xy + local * vec2(0.011, 0.0195) * clip.w, clip.zw);
    return QueryMarkerVertex(clip, local, support);
}

@fragment fn query_marker_fragment(input: QueryMarkerVertex) -> @location(0) vec4<f32> {
    let radius = length(input.local);
    if radius > 0.92 || (radius < 0.61 && radius > 0.14) { discard; }
    let scale = marker_exposure.x * marker_exposure.y;
    if radius <= 0.14 { return vec4(vec3(scale), 1.0); }
    if (input.support & 32u) == 0u { return vec4(vec3(1.0, 0.72, 0.09) * scale, 0.92); }
    let sector = 5.0 * fract(atan2(input.local.x, input.local.y) / 6.2831853);
    if abs(fract(sector) - 0.5) > 0.44 { return vec4(vec3(0.025, 0.04, 0.055) * scale, 0.95); }
    let colour = select(vec3(0.98, 0.21, 0.12), vec3(0.11, 0.95, 0.57),
        (input.support & (1u << u32(sector))) != 0u);
    return vec4(colour * scale, 0.95);
}
