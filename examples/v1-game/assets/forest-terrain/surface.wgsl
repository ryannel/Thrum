// Startup material for the bare terrain. The macro albedo comes from the
// cooked tile. Tool-scale detail is anchored in world metres, including on
// near-vertical rock where a top-projected albedo cannot represent it.
fn stone_hash(cell: vec3<i32>) -> f32 {
    let q = bitcast<vec3<u32>>(cell);
    let key = (q.x * 1597334677u) ^ (q.y * 3812015801u) ^ (q.z * 2798796415u);
    let mixed = (key ^ (key >> 16u)) * 0x7feb352du;
    return f32((mixed ^ (mixed >> 15u)) & 65535u) / 65535.0;
}

fn stone_grain(p: vec3<f32>) -> f32 {
    let b = vec3<i32>(floor(p));
    let f = fract(p);
    let a = f * f * (3.0 - 2.0 * f);
    let low = mix(
        mix(stone_hash(b), stone_hash(b + vec3(1, 0, 0)), a.x),
        mix(stone_hash(b + vec3(0, 1, 0)), stone_hash(b + vec3(1, 1, 0)), a.x), a.y);
    let high = mix(
        mix(stone_hash(b + vec3(0, 0, 1)), stone_hash(b + vec3(1, 0, 1)), a.x),
        mix(stone_hash(b + vec3(0, 1, 1)), stone_hash(b + vec3(1, 1, 1)), a.x), a.y);
    return mix(low, high, a.z);
}

fn stone_ridge(p: vec3<f32>) -> f32 {
    return 1.0 - abs(stone_grain(p) * 2.0 - 1.0);
}

fn cooked_surface(surface: CookedSurface, at: CookedSurfacePoint) -> CookedSurface {
    var out = surface;
    let footprint = max(length(dpdx(at.world)), length(dpdy(at.world)));
    let up = clamp(at.normal.y, 0.0, 1.0);
    let cliff = 1.0 - smoothstep(0.45, 0.86, up);
    let p = vec3(at.world.x + 0.49 * at.world.z,
                 at.world.y + 0.37 * at.world.x - 0.22 * at.world.z,
                 at.world.z - 0.49 * at.world.x);
    let bed_weight = (1.0 - smoothstep(0.32, 1.35, footprint)) * cliff;
    let cliff_fracture_weight = (1.0 - smoothstep(0.16, 0.62, footprint)) * cliff;
    let slope_scree_weight = 1.0 - smoothstep(0.08, 0.34, footprint);
    let chip_weight = 1.0 - smoothstep(0.03, 0.16, footprint);

    // The eroded layers are not the same stone. The near cliff has a warm
    // oxidised face, while the back crest exposes the cooler interior.
    // Anchor the pigment to the mountain, not the viewer or view distance.
    let granite = smoothstep(770.0, 1240.0, -at.world.z);
    let face = mix(vec3(0.99, 0.89, 0.77), vec3(0.70, 0.86, 0.99), granite);
    var colour = mix(vec3(1.0), face, 0.64 * cliff);
    var roughness = surface.roughness;

    // Broad mineral strata and macro ledges remain legible on the near shoulder
    // (50-70 m) and mid-valley cliffs, including self-shadowed faces lit by sky ambient.
    if bed_weight > 0.0 {
        let warp = vec3(
            stone_grain(p * 0.14 + vec3(3.1, 1.7, 5.3)),
            stone_grain(p * 0.14 + vec3(9.4, 4.2, 2.8)),
            stone_grain(p * 0.14 + vec3(6.2, 8.1, 1.5)),
        ) * 1.6;
        let q = p * vec3(0.24, 0.48, 0.27) + warp;
        let strata = stone_grain(q);
        // Upward-facing micro-ledges catch sky light; undercuts drop into cavity shadow.
        let strata_above = stone_grain(q + vec3(0.0, 0.28, 0.0));
        let ledge_ao = clamp(1.0 + (strata - strata_above) * 1.15, 0.62, 1.18);
        let crack_mask = smoothstep(0.32, 0.72, stone_grain(q * 0.8 + vec3(7.3, 2.1, 4.9)));
        let crack = smoothstep(0.74, 0.97, stone_ridge(q * vec3(1.35, 1.15, 1.35))) * crack_mask;
        let band = smoothstep(0.22, 0.72, strata);
        let mineral = mix(vec3(0.74, 0.71, 0.68), vec3(1.04, 1.01, 0.96), band);
        let rock_shade = mineral * ledge_ao * (1.0 - 0.42 * crack);
        colour *= mix(vec3(1.0), rock_shade, bed_weight);
        roughness = mix(roughness, mix(0.76, 0.98, clamp(0.5 * crack + 0.5 * (1.0 - band), 0.0, 1.0)), bed_weight * 0.65);
    }

    // Crisp fractured rock plates and broken joint crevices on close cliffs and the near shoulder.
    if cliff_fracture_weight > 0.0 {
        let j1 = stone_ridge(p * vec3(0.85, 0.68, 0.85) + vec3(1.7, 0.4, 2.9));
        let j2 = stone_ridge(p * vec3(2.15, 1.55, 1.95) + vec3(4.3, 2.1, 0.8));
        let jmask = smoothstep(0.30, 0.70, stone_grain(p * vec3(0.65, 0.55, 0.65) + vec3(2.5, 6.1, 1.3)));
        let crevice = max(smoothstep(0.74, 0.97, j1) * jmask, 0.75 * smoothstep(0.76, 0.98, j2) * (1.0 - 0.4 * jmask));
        let facet = stone_grain(p * vec3(1.35, 1.05, 1.35));
        let facet_up = stone_grain(p * vec3(1.35, 1.05, 1.35) + vec3(0.0, 0.32, 0.0));
        let shelf = clamp(1.0 + (facet - facet_up) * 1.35, 0.68, 1.18);
        let plate_tone = mix(vec3(0.86, 0.84, 0.82), vec3(1.08, 1.05, 1.01), smoothstep(0.28, 0.78, facet));
        let fracture_shade = plate_tone * shelf * (1.0 - 0.48 * crevice);
        colour *= mix(vec3(1.0), fracture_shade, cliff_fracture_weight);
        roughness = mix(roughness, mix(0.72, 0.98, crevice), cliff_fracture_weight * 0.75);
    }

    // Close ground slopes and talus (2-35 m): granular multi-octave earth, alpine gravel
    // and scattered scree flecks without isoline contour rings.
    if slope_scree_weight > 0.0 {
        let r1 = vec3(p.x * 0.86 - p.z * 0.51, p.y, p.x * 0.51 + p.z * 0.86);
        let r2 = vec3(p.x * 0.38 + p.z * 0.92, p.y, -p.x * 0.92 + p.z * 0.38);
        let g1 = stone_grain(p * vec3(1.25, 1.10, 1.25));
        let g2 = stone_grain(r1 * vec3(2.90, 2.40, 2.90) + vec3(4.1, 1.3, 7.7));
        let g3 = stone_grain(r2 * vec3(6.20, 5.40, 6.20) + vec3(9.2, 3.8, 2.4));
        let fbm = 0.48 * g1 + 0.34 * g2 + 0.18 * g3;
        // Subtle vertical micro-shading on small clods/stones so close slopes read as tactile soil & scree.
        let g2_up = stone_grain(r1 * vec3(2.90, 2.40, 2.90) + vec3(4.1, 1.65, 7.7));
        let clod_ao = clamp(1.0 + (g2 - g2_up) * 0.65, 0.78, 1.16);
        let pebble = smoothstep(0.64, 0.88, g3);
        let dry_slope = 1.0 - cliff;
        let earth_var = mix(0.76, 1.14, smoothstep(0.24, 0.78, fbm));
        let scree_tint = mix(vec3(1.0), vec3(1.14, 1.12, 1.08), pebble * dry_slope * 0.72);
        colour *= mix(vec3(1.0), scree_tint * (earth_var * clod_ao), slope_scree_weight);
        roughness = mix(roughness, mix(0.70, 0.98, clamp(1.0 - 0.55 * pebble - 0.35 * fbm, 0.0, 1.0)), slope_scree_weight * 0.75);
    }

    // Fine walking-distance mineral grit and pebble texture (2-15 m).
    if chip_weight > 0.0 {
        let r3 = vec3(p.x * 0.64 - p.z * 0.77, p.y, p.x * 0.77 + p.z * 0.64);
        let c1 = stone_grain(p * vec3(9.5, 10.5, 9.8));
        let c2 = stone_grain(r3 * vec3(17.0, 15.5, 17.0) + vec3(3.3, 6.7, 1.9));
        let grit = mix(0.76, 1.14, smoothstep(0.22, 0.78, 0.62 * c1 + 0.38 * c2));
        colour *= mix(1.0, grit, chip_weight);
        roughness = mix(roughness, mix(0.66, 0.98, 1.0 - 0.6 * c1 - 0.4 * c2), chip_weight);
    }

    out.roughness = roughness;
    out.base_colour = vec4(surface.base_colour.rgb * colour, surface.base_colour.a);
    return out;
}
