    let nov=dot(n,v);
    // Match the direct BRDF's outward hemisphere. Negative view cosines are
    // not a grazing endpoint, including two-sided raster fallback fragments.
