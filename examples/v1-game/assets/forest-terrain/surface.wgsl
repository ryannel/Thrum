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

fn cooked_surface(surface: CookedSurface, at: CookedSurfacePoint) -> CookedSurface {
    var out = surface;
    let footprint = max(length(dpdx(at.world)), length(dpdy(at.world)));
    let up = clamp(at.normal.y, 0.0, 1.0);
    let cliff = 1.0 - smoothstep(0.42, 0.85, up);
    let p = vec3(at.world.x + 0.49 * at.world.z,
                 at.world.y + 0.37 * at.world.x - 0.22 * at.world.z,
                 at.world.z - 0.49 * at.world.x);
    let bed_weight = (1.0 - smoothstep(0.36, 1.45, footprint)) * cliff;
    let chip_weight = 1.0 - smoothstep(0.045, 0.25, footprint);
    let seam_weight = 1.0 - smoothstep(0.12, 0.52, footprint);
    // The eroded layers are not the same stone. The near cliff has a warm
    // oxidised face, while the back crest exposes the cooler interior.
    // Anchor the pigment to the mountain, not the viewer or view distance.
    let granite = smoothstep(770.0, 1240.0, -at.world.z);
    let face = mix(vec3(0.99, 0.88, 0.75), vec3(0.70, 0.86, 0.99), granite);
    var colour = mix(vec3(1.0), face, 0.68 * cliff);
    // Broad mineral beds remain legible on the middle slope after the two
    // walking scales are below the pixel footprint. Only the finer scales
    // affect the valley floor. There is no texture lookup in these bands.
    if bed_weight > 0.0 {
        let bed = stone_grain(p * vec3(0.28, 0.49, 0.31));
        let seam = smoothstep(0.24, 0.65, bed);
        let oxide = mix(vec3(0.80, 0.76, 0.70), vec3(1.0, 0.99, 0.97), seam);
        colour *= mix(vec3(1.0), oxide, bed_weight);
    }
    if seam_weight > 0.0 {
        let stone = 0.62 * stone_grain(p * vec3(1.98, 1.09, 1.72))
                  + 0.38 * stone_grain(p * vec3(4.3, 3.1, 3.9));
        let splits = smoothstep(0.26, 0.68, stone);
        let contrast = mix(0.84, 0.64, cliff);
        colour *= mix(1.0, mix(contrast, 1.0, splits), seam_weight);
    }
    if chip_weight > 0.0 {
        let chips = stone_grain(p * vec3(7.7, 9.2, 8.5));
        let grit = mix(0.68, 1.0, smoothstep(0.28, 0.74, chips));
        colour *= mix(1.0, grit, chip_weight);
        out.roughness = mix(surface.roughness, mix(0.70, 0.97, chips), chip_weight);
    }
    out.base_colour = vec4(surface.base_colour.rgb * colour, surface.base_colour.a);
    return out;
}
