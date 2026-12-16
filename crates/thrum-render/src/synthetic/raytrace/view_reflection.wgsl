// Primary-ray diagnostic view shaded by `ray_hit_radiance` into the pre-tone scene target.
// Group 0: EnvironmentProducts. Group 1: HitRadianceProducts. Group 2: view (ViewAuxRecord).

@group(2) @binding(1) var<uniform> view_aux: ViewAuxRecord;

@vertex
fn vertex(@builtin(vertex_index) index: u32) -> @builtin(position) vec4<f32> {
    let triangle = array(vec2(-1.0, -1.0), vec2(3.0, -1.0), vec2(-1.0, 3.0));
    return vec4(triangle[index], 0.0, 1.0);
}

@fragment
fn fragment(@builtin(position) pixel: vec4<f32>) -> @location(0) vec4<f32> {
    let ndc = pixel.xy * view_aux.viewport_inv_viewport.zw * vec2(2.0, -2.0) + vec2(-1.0, 1.0);
    let near_h = view_aux.inverse_view_proj * vec4(ndc, 1.0, 1.0);
    let far_h = view_aux.inverse_view_proj * vec4(ndc, 0.0, 1.0);
    let origin = near_h.xyz / near_h.w;
    let segment = far_h.xyz / far_h.w - origin;
    let reach = length(segment);
    let direction = segment / max(reach, 1e-6);
    let sample = ray_hit_radiance(origin, direction, reach);
    if sample.hit {
        return vec4(sample.radiance, 1.0);
    }
    return vec4(environment_sky_radiance(direction) * environment_storage_scale(), 1.0);
}
