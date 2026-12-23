// The masked caster's vertices, after shadow.wgsl and the material's alpha test.
@vertex fn live_mesh_masked(@location(0) position: vec3<f32>, @location(2) uv: vec2<f32>,
                            @location(7) row: u32) -> MaskedCaster {
    return MaskedCaster(live_mesh_place(row, position), uv);
}

@vertex fn live_skin_masked(input: LiveSkin, @location(7) row: u32) -> MaskedCaster {
    return MaskedCaster(live_skin_place(row, input), input.uv);
}
