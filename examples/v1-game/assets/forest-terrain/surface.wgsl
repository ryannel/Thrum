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
    let chip_weight = 1.0 - smoothstep(0.018, 0.075, footprint);
    let bed_weight = 1.0 - smoothstep(0.095, 0.32, footprint);
    let chips = stone_grain(at.world * vec3(17.0, 19.0, 16.0));
    let rock = stone_grain(at.world * vec3(2.8, 6.7, 3.1));
    let veins = smoothstep(0.08, 0.29, abs(rock - 0.52));
    let grit = mix(0.63, 1.0, smoothstep(0.23, 0.71, chips));
    let relief = mix(0.76, 1.0, veins);
    let colour = mix(1.0, grit, chip_weight) * mix(1.0, relief, bed_weight);
    out.base_colour = vec4(surface.base_colour.rgb * colour, surface.base_colour.a);
    return out;
}
