// This reads the same baked bytes and plume transforms as the CPU model.
const PLUME_INTERVALS: u32 = PLUME_SIDE - 1u;
const PLUME_PLANE: u32 = PLUME_SIDE * PLUME_SIDE;

struct PlumeColumn {
    grid: vec2<f32>,
    bounds: vec2<f32>,
    strength: f32,
    age: f32,
    bytes: u32,
    delay: f32,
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
    let height = bitcast<vec2<f32>>(transform.yw);
    let weight = select(0.0, bitcast<f32>(properties.x), all(abs(local) < vec2(1.0)));
    return PlumeColumn((local + 1.0) * (f32(PLUME_INTERVALS) * 0.5), height, weight,
        bitcast<f32>(properties.y), geometry[index + 3u].x, plume_crown_delay(local));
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
    return plume_life(mix(a, b, fraction.y), f32(y) / f32(PLUME_INTERVALS), source.age, source.delay);
}

fn plume_at(source: PlumeColumn, height: f32) -> f32 {
    let at = (height - source.bounds.x) / source.bounds.y * f32(PLUME_INTERVALS);
    if at < 0.0 || at >= f32(PLUME_INTERVALS) { return 0.0; }
    let low = u32(at);
    return mix(plume_layer(source, low), plume_layer(source, low + 1u), at - f32(low));
}
