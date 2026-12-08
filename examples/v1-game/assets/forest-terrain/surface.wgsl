// Startup material for the bare terrain. The macro albedo comes from the
// cooked tile (with near-valley headroom so [0, 1] modulation never clips
// bright rock shelves or scree highlights). All centimetre-to-decimetre rock,
// fracture, scree and riverbed cobble detail is anchored in 3D world metres.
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

// Rotated multi-octave rock height field for bold granite slabs, ledges & micro-AO.
fn rock_height(p: vec3<f32>) -> f32 {
    let r1 = vec3(p.x * 0.84 - p.z * 0.54, p.y * 1.18, p.x * 0.54 + p.z * 0.84);
    let r2 = vec3(p.x * 0.42 + p.z * 0.91, p.y * 0.95, -p.x * 0.91 + p.z * 0.42);
    let n0 = stone_grain(p * vec3(0.20, 0.36, 0.22));
    let n1 = stone_grain(p * vec3(0.48, 0.78, 0.48) + vec3(1.4, 2.7, 0.9));
    let n2 = stone_ridge(r1 * vec3(1.15, 0.92, 1.15) + vec3(2.3, 1.1, 4.7));
    let n3 = stone_grain(r2 * vec3(2.75, 2.25, 2.75) + vec3(7.1, 3.4, 1.9));
    return 0.36 * n0 + 0.28 * n1 + 0.24 * (n2 * n2) + 0.12 * n3;
}

fn cooked_surface(surface: CookedSurface, at: CookedSurfacePoint) -> CookedSurface {
    // Minor-axis and geometric footprints: evaluate derivatives in uniform control flow
    // before any per-placement early exit.
    let dx_len = length(dpdx(at.world));
    let dy_len = length(dpdy(at.world));
    // Bank-kit placements (forest floor, granite rock, deadwood) use roughness <= 0.89
    // from FOREST-ASSETS WP1 and pass through untouched to preserve their accepted look.
    if surface.roughness < 0.905 {
        return surface;
    }
    var out = surface;
    let fp_min = min(dx_len, dy_len);
    let fp_geo = sqrt(dx_len * dy_len);
    let fp_aniso = mix(fp_min, fp_geo, 0.42);

    let up = clamp(at.normal.y, 0.0, 1.0);
    let cliff = 1.0 - smoothstep(0.42, 0.85, up);
    let flat_bed = smoothstep(0.88, 0.97, up);
    let near_zone = 1.0 - smoothstep(420.0, 620.0, -at.world.z);

    let p = vec3(at.world.x + 0.49 * at.world.z,
                 at.world.y + 0.28 * at.world.x - 0.19 * at.world.z,
                 at.world.z - 0.49 * at.world.x);

    // Distance fade bands: macro cliff relief extends to 450 m walls; fine scree/grit
    // fades smoothly before sub-pixel aliasing on mid-distance grazing hills.
    let cliff_macro_w = (1.0 - smoothstep(0.48, 1.85, fp_geo)) * cliff;
    let cliff_crisp_w = (1.0 - smoothstep(0.11, 0.38, fp_min)) * cliff;
    let slope_scree_w = 1.0 - smoothstep(0.065, 0.24, fp_aniso);
    let micro_grit_w = 1.0 - smoothstep(0.022, 0.085, fp_aniso);

    // The eroded layers are not the same stone. The near cliff has a warm
    // oxidised face, while the back crest exposes the cooler interior.
    let granite = smoothstep(770.0, 1240.0, -at.world.z);
    let face = mix(vec3(1.0, 0.91, 0.80), vec3(0.72, 0.87, 1.0), granite);
    // Undo the 1.38x near-valley tile headroom so neutral surfaces stay matched
    // while bright rock ledges, scree highlights and micro-facets can reach 1.0 unclipped.
    var colour = mix(vec3(1.0), vec3(0.725), near_zone) * mix(vec3(1.0), face, 0.58 * cliff);
    var roughness = surface.roughness;

    // 1. Bold granite slabs, stepped ledges and deep geological fissures on the near
    // shoulder (53-63 m) and mid-valley cliffs (100-450 m). Strong even in self-shadow.
    if cliff_macro_w > 0.0 {
        let warp = vec3(
            stone_grain(p * 0.14 + vec3(3.1, 1.7, 5.3)),
            stone_grain(p * 0.14 + vec3(9.4, 4.2, 2.8)),
            stone_grain(p * 0.14 + vec3(6.2, 8.1, 1.5)),
        ) * 1.85;
        let q = p + warp;
        let h0 = rock_height(q);
        let hy = rock_height(q + vec3(0.0, 0.30, 0.0));
        let hx = rock_height(q + vec3(0.30, 0.0, 0.0));
        // Strong upward-facing ledge sky light vs deep undercut shadow.
        let ledge_light = clamp(1.0 + (h0 - hy) * 2.85 + (h0 - hx) * 1.05, 0.42, 1.38);
        // Bold broken geological clefts and vertical crag joints (2-5 m rock blocks).
        let f_mask = smoothstep(0.24, 0.68, stone_grain(q * 0.28 + vec3(5.2, 1.8, 8.4)));
        let big_cleft = smoothstep(0.68, 0.95, stone_ridge(q * vec3(0.36, 0.24, 0.36))) * f_mask;
        let med_cleft = smoothstep(0.72, 0.96, stone_ridge(q * vec3(0.72, 0.52, 0.72) + vec3(4.1, 0.8, 2.3))) * (1.0 - 0.3 * f_mask);
        let fissure = max(big_cleft, 0.78 * med_cleft);
        let block_tone = mix(vec3(0.78, 0.76, 0.75), vec3(1.18, 1.12, 1.05), smoothstep(0.20, 0.80, h0));
        let macro_mod = block_tone * ledge_light * (1.0 - 0.62 * fissure);
        colour *= mix(vec3(1.0), macro_mod, cliff_macro_w);
        roughness = mix(roughness, mix(0.66, 0.99, clamp(0.68 * fissure + 0.32 * (1.0 - h0), 0.0, 1.0)), cliff_macro_w * 0.8);
    }

    // 2. Decimetre fractured rock plates, angular spall and crisp joint crevices
    // (full strength on the 53-63 m near shoulder and close cliffs).
    if cliff_crisp_w > 0.0 {
        let r3 = vec3(p.x * 0.76 - p.z * 0.65, p.y, p.x * 0.65 + p.z * 0.76);
        let j1 = stone_ridge(p * vec3(1.55, 1.15, 1.55) + vec3(1.7, 0.4, 2.9));
        let j2 = stone_ridge(r3 * vec3(3.30, 2.55, 3.30) + vec3(4.3, 2.1, 0.8));
        let jmask = smoothstep(0.28, 0.72, stone_grain(p * vec3(0.85, 0.70, 0.85) + vec3(2.5, 6.1, 1.3)));
        let crevice = max(smoothstep(0.74, 0.97, j1) * jmask, 0.75 * smoothstep(0.76, 0.98, j2) * (1.0 - 0.35 * jmask));
        let chip_h = stone_grain(r3 * vec3(3.8, 3.3, 3.8));
        let chip_up = stone_grain(r3 * vec3(3.8, 3.3, 3.8) + vec3(0.0, 0.24, 0.0));
        let chip_shade = clamp(1.0 + (chip_h - chip_up) * 1.55, 0.70, 1.24);
        let plate = mix(0.84, 1.14, smoothstep(0.26, 0.76, chip_h));
        let crisp_mod = plate * chip_shade * (1.0 - 0.46 * crevice);
        colour *= mix(vec3(1.0), vec3(crisp_mod), cliff_crisp_w);
        roughness = mix(roughness, mix(0.66, 0.99, clamp(0.65 * crevice + 0.35 * (1.0 - chip_h), 0.0, 1.0)), cliff_crisp_w * 0.75);
    }

    // 3. Close foreground slopes, talus and dry riverbed (2-35 m): domain-warped
    // alpine scree stones, broken earth and riverbed cobbles (no lattice grid).
    if slope_scree_w > 0.0 {
        let w = (stone_grain(p * 0.95 + vec3(2.1, 5.4, 3.7)) - 0.5) * 0.55;
        let pw = p + vec3(w, -w * 0.4, w * 0.8);
        let r1 = vec3(pw.x * 0.86 - pw.z * 0.51, pw.y, pw.x * 0.51 + pw.z * 0.86);
        let r2 = vec3(pw.x * 0.38 + pw.z * 0.92, pw.y, -pw.x * 0.92 + pw.z * 0.38);
        let patch_v = stone_grain(pw * vec3(0.90, 0.85, 0.90));
        let stone_a = stone_grain(r1 * vec3(2.6, 2.3, 2.6) + vec3(4.1, 1.3, 7.7));
        let stone_a_up = stone_grain(r1 * vec3(2.6, 2.3, 2.6) + vec3(4.1, 1.58, 7.7));
        let stone_b = stone_grain(r2 * vec3(6.1, 5.5, 6.1) + vec3(9.2, 3.8, 2.4));
        let stone_b_up = stone_grain(r2 * vec3(6.1, 5.5, 6.1) + vec3(9.2, 4.10, 2.4));

        // Directional micro-relief on individual decimetre stones & earth clods.
        let micro_lit = clamp(1.0 + (stone_a - stone_a_up) * 1.35 + (stone_b - stone_b_up) * 1.05, 0.62, 1.28);
        let dry_slope = 1.0 - cliff;
        let pebble = smoothstep(0.60, 0.84, stone_b);
        let cobble = smoothstep(0.48, 0.80, stone_a) * flat_bed;
        let soil_var = mix(0.74, 1.15, smoothstep(0.20, 0.80, 0.55 * patch_v + 0.45 * stone_a));
        let stone_tint = mix(vec3(1.0), vec3(1.22, 1.19, 1.14), max(pebble * dry_slope * 0.72, cobble * 0.62));
        let dark_pocket = 1.0 - 0.28 * (1.0 - smoothstep(0.18, 0.48, stone_b)) * dry_slope;
        let scree_mod = stone_tint * (soil_var * micro_lit * dark_pocket);
        colour *= mix(vec3(1.0), scree_mod, slope_scree_w);
        roughness = mix(roughness, mix(0.60, 0.98, clamp(1.0 - 0.65 * max(pebble, cobble) - 0.25 * stone_a, 0.0, 1.0)), slope_scree_w * 0.85);
    }

    // 4. Fine walking-distance gravel, mineral grit and rock micro-pitting (2-15 m).
    if micro_grit_w > 0.0 {
        let r4 = vec3(p.x * 0.64 - p.z * 0.77, p.y, p.x * 0.77 + p.z * 0.64);
        let c1 = stone_grain(p * vec3(11.0, 11.5, 11.0));
        let c2 = stone_grain(r4 * vec3(21.0, 19.5, 21.0) + vec3(3.3, 6.7, 1.9));
        let c1_up = stone_grain(p * vec3(11.0, 11.5, 11.0) + vec3(0.0, 0.28, 0.0));
        let grit_lit = clamp(1.0 + (c1 - c1_up) * 1.1, 0.74, 1.24);
        let grit = mix(0.72, 1.22, smoothstep(0.22, 0.78, 0.58 * c1 + 0.42 * c2)) * grit_lit;
        colour *= mix(vec3(1.0), vec3(grit), micro_grit_w);
        roughness = mix(roughness, mix(0.58, 0.98, 1.0 - 0.55 * c1 - 0.45 * c2), micro_grit_w);
    }

    // Clamp cleanly inside [0.18, 1.0] (matching cooked_hooked_material's [0, 1] contract).
    out.roughness = clamp(roughness, 0.55, 0.99);
    out.base_colour = vec4(clamp(surface.base_colour.rgb * colour, vec3(0.18), vec3(1.0)), surface.base_colour.a);
    return out;
}
