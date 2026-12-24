    let sun = direct_brdf(surface_base,metalness,roughness,n,
            light.direction_to_light.xyz,v,sun_irradiance(input.world_position)*sun_factor,h,fresnel_power);
    return opaque_radiance(input, surface_base, metalness, roughness, n, v, surface_ao,
        sun, material.emissive_cutoff.rgb*emissive.rgb, submerged);
}
