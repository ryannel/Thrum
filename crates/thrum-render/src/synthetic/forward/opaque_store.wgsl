        + material.emissive_cutoff.rgb*emissive.rgb;
    // Keep scene radiance above one. Repair unsupported presentation arithmetic
    // before pre-exposure and bound only to the finite fp16 storage envelope.
    let finite = select(vec3(0.0), colour, colour >= vec3(0.0));
    let bounded = min(finite, vec3(3.402823e38));
    let aerial = aerial_colour(bounded, input.world_position, input.position);
    return vec4(clamp(aerial*scene_storage_scale(),vec3(0.0),vec3(MAX_FINITE_HALF)),1.0);
}
