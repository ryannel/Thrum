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

// Low relief on exposed ground, where broad albedo alone makes footsteps
// look out of scale. Keep each clast inside its cell so it costs one cell
// lookup and cannot pop at the boundary. Distinct lattice orientations and
// sizes break up the pattern without adding a separate resident material.
fn gravel_clast(p: vec2<f32>, width: f32, salt: i32) -> vec2<f32> {
    let cell = vec3<i32>(vec2<i32>(floor(p)), salt);
    let centre = 0.5 + 0.40 * (vec2(stone_hash(cell), stone_hash(cell + vec3(0, 0, 1))) - 0.5);
    let form = stone_hash(cell + vec3(0, 0, 2));
    let grain = stone_hash(cell + vec3(0, 0, 3));
    let within = fract(p);
    let local = within - centre;
    let q = vec2(local.x + local.y * (0.50 * form - 0.25), local.y * (1.05 + 0.42 * form));
    let roundness = length(q);
    let facets = max(abs(q.y), 0.80 * abs(q.x) + 0.48 * abs(q.y));
    let edge = mix(roundness, facets, 0.52);
    let radius = 0.105 + 0.105 * form;
    let aa = clamp(width * 0.64, 0.009, 0.105);
    let inside = 1.0 - smoothstep(radius - aa, radius + aa, edge);
    let packed = 1.0 - smoothstep(radius + aa, radius + aa + 0.026, edge);
    let rind = inside * smoothstep(radius * 0.52, radius, edge) * (0.50 + 0.5 * grain);
    let border = min(within, 1.0 - within);
    let cell_weight = smoothstep(0.0, 0.040, min(border.x, border.y));
    return cell_weight * vec2(inside * (0.64 + 0.36 * grain), max(0.0, packed - inside) + 0.35 * rind);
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
    let chip_weight = (1.0 - smoothstep(0.045, 0.25, footprint)) * cliff;
    let seam_weight = (1.0 - smoothstep(0.12, 0.52, footprint)) * cliff;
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
        let stone = stone_grain(p * vec3(1.98, 1.09, 1.72));
        let splits = smoothstep(0.22, 0.66, stone);
        colour *= mix(1.0, mix(0.66, 1.0, splits), seam_weight);
    }
    if chip_weight > 0.0 {
        let chips = stone_grain(p * vec3(7.7, 9.2, 8.5));
        let grit = mix(0.53, 1.0, smoothstep(0.29, 0.74, chips));
        colour *= mix(1.0, grit, chip_weight);
        out.roughness = mix(surface.roughness, mix(0.66, 0.97, chips), chip_weight);
    }
    let floor_weight = smoothstep(0.51, 0.84, up)
        * (1.0 - smoothstep(45.0, 91.0, at.world.y));
    let gravel_weight = floor_weight * (1.0 - smoothstep(0.070, 0.15, footprint));
    let grit_weight = floor_weight * (1.0 - smoothstep(0.019, 0.047, footprint));
    if gravel_weight > 0.0 {
        let xz = at.world.xz;
        let cluster = smoothstep(0.22, 0.73, stone_grain(p * vec3(0.62, 0.23, 0.62)));
        let gravel = gravel_clast(vec2(xz.x + 0.51 * xz.y, xz.y - 0.51 * xz.x) * 2.8,
                                  footprint * 2.8, 41);
        let weight = gravel_weight * (0.22 + 0.78 * cluster);
        let pigment = mix(vec3(0.59, 0.54, 0.47), vec3(0.98, 0.97, 0.92), gravel.x);
        colour *= mix(vec3(1.0), pigment * (1.0 - 0.38 * gravel.y), weight);
        out.roughness = mix(out.roughness, mix(0.96, 0.67, gravel.x), weight);
    }
    if grit_weight > 0.0 {
        let xz = at.world.xz;
        let grit = gravel_clast(vec2(xz.x - 0.31 * xz.y, xz.y + 0.31 * xz.x) * 8.6,
                                footprint * 8.6, 97);
        colour *= mix(1.0, 0.75 + 0.23 * grit.x - 0.39 * grit.y, grit_weight);
    }
    out.base_colour = vec4(surface.base_colour.rgb * colour, surface.base_colour.a);
    return out;
}
