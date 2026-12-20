    let colour = sun
        + local_radiance(surface_base,metalness,roughness,n,v,input.world_position,input.position)
        + indirect
        + emission;
    // Keep scene radiance above one. Repair unsupported presentation arithmetic
    // before pre-exposure and bound only to the finite fp16 storage envelope.
    let finite = select(vec3(0.0), colour, colour >= vec3(0.0));
    let bounded = min(finite, vec3(3.402823e38));
