struct MoverVertex {
    @builtin(position) position: vec4<f32>,
    @location(0) world: vec3<f32>,
    @location(1) @interpolate(flat) normal: vec3<f32>,
    @location(2) current: vec4<f32>,
    @location(3) previous: vec4<f32>,
    @location(4) @interpolate(flat) emissive: u32,
}
@group(2) @binding(0) var<uniform> mover: MoverPlacement;

@vertex fn mover_vertex(@builtin(vertex_index) vertex: u32) -> MoverVertex {
    let normals = array<vec3<f32>, 6>(vec3(1.0, 0.0, 0.0), vec3(-1.0, 0.0, 0.0),
        vec3(0.0, 1.0, 0.0), vec3(0.0, -1.0, 0.0), vec3(0.0, 0.0, 1.0), vec3(0.0, 0.0, -1.0));
    let is_lamp = vertex >= 36u;
    let local = select(vertex, vertex - 36u, is_lamp);
    let corner = mover_corner(local);
    let lamp = mover.lamp.xyz + (corner + vec3(0.0, 0.5, 0.0)) * vec3(0.24, 0.30, 0.24);
    let world = select(mover_point(corner, mover.now, mover.turn), lamp, is_lamp);
    let before = select(mover_point(corner, mover.before, mover.previous_turn), lamp, is_lamp);
    let normal = mover_turn(mover.turn, normals[local / 6u]);
    return MoverVertex(view.view_proj * vec4(world, 1.0), world, normal,
        view.unjittered_view_proj * vec4(world, 1.0), view.previous_view_proj * vec4(before, 1.0),
        select(0u, 1u, is_lamp));
}

@fragment fn mover_fragment(input: MoverVertex) -> FragmentOutput {
    var colour: vec3<f32>;
    if input.emissive != 0u {
        // Warm glowing courtyard lantern (~140,000 cd/m² warm amber) so it blooms richly at dusk.
        let emission = vec3(140000.0, 72000.0, 24000.0);
        colour = aerial_colour(emission, input.world, input.position);
    } else {
        let albedo = vec3(0.22, 0.27, 0.36);
        let lit = sun_irradiance(input.world) * max(dot(input.normal, light.direction_to_light.xyz), 0.0)
            + ambient_source(input.normal);
        colour = aerial_colour(albedo * lit / 3.14159265, input.world, input.position);
    }
    var motion = vec2(65504.0);
    if input.current.w > 0.0 && input.previous.w > 0.0 {
        motion = (input.previous.xy / input.previous.w - input.current.xy / input.current.w)
            * vec2(0.5, -0.5) * view_aux.viewport_inv_viewport.xy;
    }
    return FragmentOutput(vec4(min(colour * scene_storage_scale(), vec3(65504.0)), 1.0), motion, 1.0);
}
