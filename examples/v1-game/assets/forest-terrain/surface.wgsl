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

fn channel_x(z: f32) -> f32 {
    return -23.0 + 20.0 * sin(-z / 77.0) + 35.0 * smoothstep(-25.0, 490.0, -z);
}

fn approx_water_y(z: f32) -> f32 {
    return 7.12 + 1.15 * (1.0 - smoothstep(-44.0, -13.0, z));
}

fn cooked_surface(surface: CookedSurface, at: CookedSurfacePoint) -> CookedSurface {
    // Minor-axis and geometric footprints: evaluate derivatives in uniform control flow
    // before any per-placement branching.
    let dx_len = length(dpdx(at.world));
    let dy_len = length(dpdy(at.world));
    let ch_x = channel_x(at.world.z);
    let east_dist = at.world.x - ch_x;
    let abs_dist = abs(east_dist);
    let water_y = approx_water_y(at.world.z);

    // Granite rock (roughness 0.8471) and deadwood (0.771) from FOREST-ASSETS WP1
    // keep their authored look, adding only a subtle dark wet-shore collar where
    // river rocks emerge from the riffle or pool waterline.
    if surface.roughness < 0.865 {
        var prop = surface;
        let wet_rock = (1.0 - smoothstep(-0.08, 0.36, at.world.y - water_y))
            * (1.0 - smoothstep(7.5, 11.5, abs_dist));
        prop.base_colour = vec4(prop.base_colour.rgb * mix(1.0, 0.44, wet_rock), prop.base_colour.a);
        prop.roughness = mix(prop.roughness, 0.34, wet_rock * 0.72);
        return prop;
    }

    let is_bank_floor = surface.roughness < 0.905;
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

    // 5. Wet-shore cobble darkening along the river waterline on both banks.
    let wet_shore = (1.0 - smoothstep(-0.12, 0.42, at.world.y - water_y))
        * (1.0 - smoothstep(7.5, 12.2, abs_dist));
    colour *= mix(1.0, 0.48, wet_shore);
    roughness = mix(roughness, 0.36, wet_shore * 0.72);

    // 6. Seamless forest-floor blending on the walking-distance east bank.
    // CookedSurface.base_colour is a MULTIPLICATIVE factor on each placement's texture:
    //   - terrain tiles (stone-XX-YY.png) bake pigment() * 1.38 headroom, so multiplying
    //     by colour (already scaled by 0.725 in near_zone) yields the natural hillside/cobble
    //     albedo directly without any dark perimeter apron.
    //   - dressed-bank-floor binds FOREST-ASSETS WP1 floor-colour.jpg (linear mean
    //     [0.338, 0.217, 0.131]). Outside needle_mask (at the stony river margin and far
    //     uphill/upstream/downstream perimeter), divide the target linear earth/cobble
    //     albedo by FLOOR_TEX_MEAN so both sides of every mesh edge match in linear colour.
    if is_bank_floor {
        let edge_n = (stone_grain(at.world * vec3(0.14, 0.08, 0.14) + vec3(2.3, 0.7, 5.1)) - 0.5) * 2.0;
        let moss_n = stone_grain(at.world * vec3(0.19, 0.12, 0.19) + vec3(8.1, 1.4, 3.6));
        let duff_n = stone_grain(at.world * vec3(0.46, 0.30, 0.46) + vec3(1.7, 4.9, 6.2));
        let scree_patch = smoothstep(0.60, 0.86, stone_ridge(at.world * vec3(0.16, 0.10, 0.16) + vec3(3.9, 0.6, 7.2)));
        let detail_mod = colour / 0.725;

        // Stony river margin follows height above the local waterline (~0.0..0.95 m) and
        // channel distance so both the narrow riffle shore and wider pool shore show a
        // natural damp cobble margin before pine needles begin on dry soil.
        let above_water = at.world.y - water_y;
        let river_fade = smoothstep(0.45, 1.45, above_water + 0.18 * edge_n)
            * smoothstep(5.4, 8.8, east_dist + 0.8 * edge_n);
        let uphill_fade = 1.0 - smoothstep(7.0, 16.5, at.world.x + 1.5 * edge_n);
        let z_fade = smoothstep(-43.0, -34.0, at.world.z + 1.5 * edge_n)
            * (1.0 - smoothstep(18.0, 27.5, at.world.z + 1.5 * edge_n));
        // Exposed rocky scree ribs and steeper soil breaks poke through the needle litter.
        let scree_cut = 1.0 - 0.72 * scree_patch * smoothstep(3.0, 14.0, east_dist);
        let needle_mask = river_fade * uphill_fade * z_fade * smoothstep(0.60, 0.86, up) * scree_cut;

        // Break up the 2 m needle repeat beyond walking distance with organic humus/moss
        // patches, darker damp duff in hollows, and retained decimetre stone/clod relief.
        let humus_tone = mix(vec3(0.62, 0.58, 0.50), vec3(1.04, 0.98, 0.90), smoothstep(0.18, 0.82, duff_n));
        let moss_patch = smoothstep(0.50, 0.84, moss_n) * (1.0 - smoothstep(12.0, 26.0, east_dist));
        let floor_relief = mix(vec3(1.0), clamp(detail_mod, vec3(0.58), vec3(1.32)), 0.48);
        let floor_factor = surface.base_colour.rgb * humus_tone * floor_relief
            * mix(vec3(1.0), vec3(0.72, 0.82, 0.60), moss_patch * 0.58)
            * mix(1.0, 0.50, wet_shore);
        let floor_rough = clamp(
            surface.roughness + (duff_n - 0.5) * 0.16 - moss_patch * 0.06,
            0.74,
            0.96,
        );

        // Linear target albedos matching generate.py pigment() * near_headroom * 0.725:
        //   - hillside olive-earth: ~[0.105, 0.098, 0.042]
        //   - stony river cobble:   ~[0.195, 0.185, 0.132]
        // Divided by floor-colour.jpg linear mean [0.338, 0.217, 0.131] to get the
        // multiplicative factor for CookedSurface.base_colour.
        let floor_tex_mean = vec3(0.338, 0.217, 0.131);
        let stony_margin = 1.0 - smoothstep(0.55, 1.85, above_water + 0.20 * edge_n);
        let hillside_target = mix(vec3(0.100, 0.094, 0.041), vec3(0.132, 0.114, 0.062), smoothstep(0.25, 0.78, moss_n));
        let cobble_target = vec3(0.195, 0.184, 0.130);
        let perimeter_target = mix(hillside_target, cobble_target, max(stony_margin, scree_patch * 0.55));
        let perimeter_factor = clamp((perimeter_target / floor_tex_mean) * detail_mod, vec3(0.06), vec3(1.0));
        let terrain_rough = clamp(roughness, 0.52, 0.99);

        out.base_colour = vec4(clamp(mix(perimeter_factor, floor_factor, needle_mask), vec3(0.04), vec3(1.0)), surface.base_colour.a);
        out.roughness = mix(terrain_rough, floor_rough, needle_mask);
        return out;
    }

    out.roughness = clamp(roughness, 0.55, 0.99);
    out.base_colour = vec4(clamp(surface.base_colour.rgb * colour, vec3(0.03), vec3(1.0)), surface.base_colour.a);
    return out;
}
