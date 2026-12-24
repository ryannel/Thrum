// The shaded vertex of a copy, after the scene's source, cooked.wgsl and live.wgsl.
fn live_vertex(row: u32, position: vec3<f32>, before: vec3<f32>, normal: vec3<f32>,
               uv: vec2<f32>) -> VertexOutput {
    let options = live_options(row);
    let by = live_matrix(row);
    let world = live_point(by, position);
    let moved = options.y & 1u;
    let facing = options.y >> 1u;
    let turned = live_normal(live_matrix(select(row, facing, facing != 0u)), normal);
    let flat = turned / (abs(turned.x) + abs(turned.y) + abs(turned.z));
    let folded = select((1.0 - abs(flat.yx)) * select(vec2(-1.0), vec2(1.0), flat.xy >= vec2(0.0)),
        flat.xy, flat.z >= 0.0);
    let still = mat4x4<f32>(1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0,
        0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0);
    var output = cooked_vertex_at(view, world, folded, uv, still, moved);
    output.material = options.x;
    if moved != 0u {
        let old = live_point(live_matrix(row + 3u), before);
        output.clip_delta = view.previous_view_proj * vec4(old, 1.0) - output.current_clip;
    }
    return output;
}

@vertex fn live_mesh(@location(0) position: vec3<f32>, @location(1) normal_oct: vec2<f32>,
                     @location(2) uv: vec2<f32>, @location(7) row: u32) -> VertexOutput {
    return live_vertex(row, position, position, cooked_octahedral(normal_oct), uv);
}

@vertex fn live_skin(input: LiveSkin, @location(7) row: u32) -> VertexOutput {
    let options = live_options(row);
    let by = live_pose(options.z, input.joint, input.weight);
    let position = live_point(by, input.position);
    var before = position;
    if (options.y & 1u) != 0u {
        before = live_point(live_pose(options.w, input.joint, input.weight), input.position);
    }
    return live_vertex(row, position, before, live_normal(by, input.normal), input.uv);
}
