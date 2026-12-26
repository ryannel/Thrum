    // The pixels of a quad may read this light together, so it comes before what a single one decides. A
    // surface seen from behind looks at it too, or a compiler might move what only the others need.
    let far_field=ambient_irradiance(n,world_position,pixel_position);
    let nov=dot(n,v);
    // Match the direct BRDF's outward hemisphere. Negative view cosines are
    // not a grazing endpoint, including two-sided raster fallback fragments.
