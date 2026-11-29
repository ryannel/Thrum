    // AO affects the ambient source only; direct Sun and local lights retain
    // their independent visibility and incident irradiance.
    let surface_base = material.base.rgb*base.rgb;
    let metalness = material.surface.z*orm.b;
    let roughness = material.surface.y*orm.g;
    let colour = direct_brdf(surface_base,metalness,roughness,n,
            light.direction_to_light.xyz,v,direct_sun*sun_factor,h,fresnel_power)
        + local_radiance(surface_base,metalness,roughness,n,v,input.world_position,input.position)
