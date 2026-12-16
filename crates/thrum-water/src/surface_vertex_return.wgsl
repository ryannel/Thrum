,current,previous,body,surf_weight,
        vec4(surf_normal, surf_variance), resolved_face * max(0.0, transformed.w - 1.0), crest_map, crest_slope, old_world, tangent_x, tangent_z, sheet_plane);
}

@vertex fn water_vertex(@location(0) vertex: vec4<f32>, @builtin(vertex_index) index: u32) -> VertexOut {
    var output = displaced_water_vertex(vertex, index, true);
    output.before_lens = previous_lens_clip(output.before_lens);
    return output;
}
