struct OverlayVertex {
    @builtin(position) position: vec4<f32>,
    @location(0) world: vec3<f32>,
    @location(1) colour: vec3<f32>,
}

@vertex fn overlay_vertex(
    @location(0) pos: vec3<f32>,
    @location(1) colour: vec3<f32>,
) -> OverlayVertex {
    return OverlayVertex(view.view_proj * vec4(pos, 1.0), pos, colour);
}

@fragment fn overlay_fragment(input: OverlayVertex) -> FragmentOutput {
    let colour = aerial_colour(input.colour, input.world, input.position);
    return FragmentOutput(vec4(min(colour * scene_storage_scale(), vec3(65504.0)), 1.0), vec2(65504.0), 1.0);
}
