    // AO affects the ambient source only; direct Sun and local lights retain
    // their independent visibility and incident irradiance.
    // Material occlusion (the record's strength times the ORM texture's red) attenuates
    // ambient light alone. Flag bit 0 marks an occlusion-only texture, such as a greyscale
    // map with R = G = B, whose green and blue must not scale roughness or metalness.
    let surface_ao = clamp(material.surface.x*orm.r, 0.0, 1.0);
    let orm_rm = select(orm.gb, vec2(1.0), (material.flags.x & 1u) != 0u);
    let surface_base = material.base.rgb*base.rgb;
    let metalness = material.surface.z*orm_rm.y;
    let roughness = material.surface.y*orm_rm.x;
    var n = select(shading_normal, -shading_normal, scene_two_sided_material && !front_facing);
    var v = vec3(0.0,0.0,-1.0);
    var h = light.half_vector_fresnel.xyz;
    var fresnel_power = light.half_vector_fresnel.w;
    if view_aux.flags.x == 1u {
        v = normalize(view.camera_xyz_time.xyz-input.world_position);
        let hv = light.direction_to_light.xyz+v;
        h = v;
        if dot(hv,hv)>0.000001 { h = normalize(hv); }
        fresnel_power = pow(clamp(1.0-dot(v,h),0.0,1.0),5.0);
    }
    // Smooth interpolation can put a shading normal behind V on the visible
    // face: a front-facing triangle, or either face of a two-sided material
    // once its normal is oriented to the raster side above. Lift it just onto
    // V's visible side, so direct, local and environment lighting share a valid
    // normal and its tangential slope stays continuous through zero. Reflecting
    // it instead flips grazing slopes that face the Sun away from a camera
    // looking into it. Preserve real raster backfaces of one-sided materials and
    // the authored normal used above for geometric shadow bias.
    if front_facing || scene_two_sided_material {
        let behind = dot(n,v)-0.01;
        if behind < 0.0 { n = normalize(n-behind*v); }
    }
    let sun = direct_brdf(surface_base,metalness,roughness,n,
            light.direction_to_light.xyz,v,sun_irradiance(input.world_position)*sun_factor,h,fresnel_power);
    return opaque_radiance(input, surface_base, metalness, roughness, n, v, surface_ao,
        sun, material.emissive_cutoff.rgb*emissive.rgb, submerged);
}
