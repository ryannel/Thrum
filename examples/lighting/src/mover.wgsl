struct MoverVertex {
    @builtin(position) position: vec4<f32>,
    @location(0) world: vec3<f32>,
    @location(1) @interpolate(flat) normal: vec3<f32>,
    @location(2) current: vec4<f32>,
    @location(3) previous: vec4<f32>,
}
struct MoverPlacement { now: vec4<f32>, before: vec4<f32> }
@group(2) @binding(0) var<uniform> mover: MoverPlacement;

@vertex fn mover_vertex(@builtin(vertex_index) vertex: u32) -> MoverVertex {
    let corners = array<u32, 36>(1u, 3u, 7u, 1u, 7u, 5u, 0u, 4u, 6u, 0u, 6u, 2u,
                                 2u, 6u, 7u, 2u, 7u, 3u, 0u, 1u, 5u, 0u, 5u, 4u,
                                 4u, 5u, 7u, 4u, 7u, 6u, 0u, 2u, 3u, 0u, 3u, 1u);
    let normals = array<vec3<f32>, 6>(vec3(1.0, 0.0, 0.0), vec3(-1.0, 0.0, 0.0),
        vec3(0.0, 1.0, 0.0), vec3(0.0, -1.0, 0.0), vec3(0.0, 0.0, 1.0), vec3(0.0, 0.0, -1.0));
    let c = corners[vertex];
    let corner = vec3(f32(c & 1u), f32((c >> 1u) & 1u), f32((c >> 2u) & 1u)) - vec3(0.5, 0.0, 0.5);
    let offset = corner * vec3(0.6, 1.4, 0.6);
    let world = mover.now.xyz + offset;
    let before = mover.before.xyz + offset;
    return MoverVertex(view.view_proj * vec4(world, 1.0), world, normals[vertex / 6u],
        view.unjittered_view_proj * vec4(world, 1.0), view.previous_view_proj * vec4(before, 1.0));
}

@fragment fn mover_fragment(input: MoverVertex) -> FragmentOutput {
    let albedo = vec3(0.22, 0.27, 0.36);
    let lit = sun_irradiance(input.world) * max(dot(input.normal, light.direction_to_light.xyz), 0.0)
        + ambient_source(input.normal);
    let colour = aerial_colour(albedo * lit / 3.14159265, input.world, input.position);
    var motion = vec2(65504.0);
    if input.current.w > 0.0 && input.previous.w > 0.0 {
        motion = (input.previous.xy / input.previous.w - input.current.xy / input.current.w)
            * vec2(0.5, -0.5) * view_aux.viewport_inv_viewport.xy;
    }
    return FragmentOutput(vec4(min(colour * scene_storage_scale(), vec3(65504.0)), 1.0), motion, 1.0);
}
