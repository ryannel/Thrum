// Secondary-view fragment entries for octahedral impostors (e.g. water basin mirrors).

@fragment fn impostor_secondary_fragment(input: ImpostorVarying) -> SecondaryOpaqueOutput {
    if plant_dissolved(input.position.xy, unpack2x16unorm(input.view_indices.w)) { discard; }
    let surf = impostor_evaluate(input);
    let cutoff = max(input.phase_flags.z, impostor_table.current_wind.w);
    if surf.coverage < cutoff { discard; }
    let vout = impostor_vertex_output(input, surf);
    if outside_secondary_clip(vout) { discard; }
    let receiver = unshadowed_receiver(vout);
    let colour = shade_material(vout, receiver, true, false, impostor_material(surf.albedo, input.view_weights.w), surf.world_normal);
    return secondary_fragment_output(colour);
}

@fragment fn impostor_secondary_shadowed_fragment(input: ImpostorVarying) -> SecondaryOpaqueOutput {
    if plant_dissolved(input.position.xy, unpack2x16unorm(input.view_indices.w)) { discard; }
    let surf = impostor_evaluate(input);
    let cutoff = max(input.phase_flags.z, impostor_table.current_wind.w);
    if surf.coverage < cutoff { discard; }
    let vout = impostor_vertex_output(input, surf);
    if outside_secondary_clip(vout) { discard; }
    let receiver = forward_shadow_receiver(vout);
    let colour = shade_material(vout, receiver, true, true, impostor_material(surf.albedo, input.view_weights.w), surf.world_normal);
    return secondary_fragment_output(colour);
}
