// This reads the same baked bytes and plume transforms as the CPU model.
const PLUME_INTERVALS: u32 = PLUME_SIDE - 1u;
const PLUME_PLANE: u32 = PLUME_SIDE * PLUME_SIDE;

struct PlumeColumn {
    grid: vec2<f32>,
    bounds: vec2<f32>,
    strength: f32,
    age: f32,
    bytes: u32,
    // Inverse horizontal half widths in metres.
    inverse_half: vec2<f32>,
}

fn plume_column(column: vec2<f32>, index: u32) -> PlumeColumn {
    let transform = geometry[index];
    let properties = geometry[index + 1u];
    let horizontal = bitcast<vec4<f32>>(geometry[index + 2u]);
    let whole = vec2<i32>(floor(column)) - bitcast<vec2<i32>>(transform.xz);
    let fraction = vec2<i32>(round(fract(column) * 65536.0)) - vec2<i32>(properties.zw);
    var delta = vec2<f32>(whole) + vec2<f32>(fraction) / 65536.0;
    if all(abs(whole) < vec2(32767)) {
        delta = vec2<f32>(whole * 65536 + fraction) / 65536.0;
    }
    let local = vec2(dot(delta, horizontal.xy), dot(delta, vec2(-horizontal.y, horizontal.x)))
        * horizontal.zw;
    let age = bitcast<f32>(properties.y);
    let height = bitcast<vec2<f32>>(transform.yw) * vec2(1.0, plume_rise(age, plume_crown_delay(local)));
    let weight = select(0.0, bitcast<f32>(properties.x), all(abs(local) < vec2(1.0)));
    return PlumeColumn((local + 1.0) * (f32(PLUME_INTERVALS) * 0.5), height, weight,
        age, geometry[index + 3u].x, horizontal.zw);
}

fn plume_byte(index: u32) -> f32 {
    let word = geometry[index / 16u][index / 4u % 4u];
    return f32((word >> (8u * (index % 4u))) & 255u) / 255.0;
}

fn plume_layer(source: PlumeColumn, y: u32) -> f32 {
    let lower = min(vec2<u32>(source.grid), vec2(PLUME_INTERVALS - 1u));
    let offset = source.bytes + y * PLUME_PLANE + lower.y * PLUME_SIDE + lower.x;
    let fraction = source.grid - vec2<f32>(lower);
    let a = mix(plume_byte(offset), plume_byte(offset + 1u), fraction.x);
    let b = mix(plume_byte(offset + PLUME_SIDE), plume_byte(offset + PLUME_SIDE + 1u), fraction.x);
    return plume_life(mix(a, b, fraction.y), f32(y) / f32(PLUME_INTERVALS), source.age, source.strength);
}

fn plume_at(source: PlumeColumn, height: f32) -> f32 {
    let at = (height - source.bounds.x) / source.bounds.y * f32(PLUME_INTERVALS);
    if at < 0.0 || at >= f32(PLUME_INTERVALS) { return 0.0; }
    let low = u32(at);
    return mix(plume_layer(source, low), plume_layer(source, low + 1u), at - f32(low));
}

// Filtered mips follow each profile's base in the shared bytes. Each keeps a zero
// border but at the base, and life applies at the mip's own height knots.
const PLUME_MIP_BASES = array<u32, 4>(0u, PLUME_PLANE * PLUME_SIDE,
    PLUME_PLANE * PLUME_SIDE + (1u + (PLUME_INTERVALS >> 1u)) * (1u + (PLUME_INTERVALS >> 1u)) * (1u + (PLUME_INTERVALS >> 1u)),
    PLUME_PLANE * PLUME_SIDE + (1u + (PLUME_INTERVALS >> 1u)) * (1u + (PLUME_INTERVALS >> 1u)) * (1u + (PLUME_INTERVALS >> 1u))
        + (1u + (PLUME_INTERVALS >> 2u)) * (1u + (PLUME_INTERVALS >> 2u)) * (1u + (PLUME_INTERVALS >> 2u)));

fn plume_mip(source: PlumeColumn, uv: vec3<f32>, mip: u32) -> f32 {
    let side = 1u + (PLUME_INTERVALS >> mip);
    let p = uv * f32(side - 1u);
    let lo = min(vec3<u32>(p), vec3(side - 2u));
    let f = p - vec3<f32>(lo);
    let offset = source.bytes + PLUME_MIP_BASES[mip] + lo.x + side * (lo.z + side * lo.y);
    let slab = side * side;
    let low = mix(
        mix(plume_byte(offset), plume_byte(offset + 1u), f.x),
        mix(plume_byte(offset + side), plume_byte(offset + side + 1u), f.x), f.z);
    let high = mix(
        mix(plume_byte(offset + slab), plume_byte(offset + slab + 1u), f.x),
        mix(plume_byte(offset + slab + side), plume_byte(offset + slab + side + 1u), f.x), f.z);
    let knot = 1.0 / f32(side - 1u);
    return mix(plume_life(low, f32(lo.y) * knot, source.age, source.strength),
        plume_life(high, f32(lo.y + 1u) * knot, source.age, source.strength), f.y);
}

// The profile filtered to a voxel of the given horizontal and vertical size,
// so a coarse level resamples the support rather than aliasing it.
fn plume_filtered(source: PlumeColumn, height: f32, voxel: vec2<f32>) -> f32 {
    let y = (height - source.bounds.x) / source.bounds.y;
    if y < 0.0 || y >= 1.0 { return 0.0; }
    let texels = f32(PLUME_INTERVALS) * max(0.5 * voxel.x * max(source.inverse_half.x, source.inverse_half.y),
        voxel.y / source.bounds.y);
    let mip = clamp(log2(max(texels, 1.0)), 0.0, 3.0);
    let lo = min(u32(mip), 2u);
    let uv = vec3(source.grid.x, y * f32(PLUME_INTERVALS), source.grid.y) / f32(PLUME_INTERVALS);
    return mix(plume_mip(source, uv, lo), plume_mip(source, uv, lo + 1u), mip - f32(lo));
}
