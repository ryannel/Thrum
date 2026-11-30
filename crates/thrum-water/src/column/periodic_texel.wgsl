fn periodic_texel(uv: vec2<f32>, layer: i32, mip: i32) -> vec4<f32> {
    // Query tolerances apply to the exact box mips. Hardware uses an
    // implementation-defined precision for the interpolation weights.
    let extent = vec2<i32>(textureDimensions(cascades, mip));
    let coord = fract(uv) * vec2<f32>(extent) - 0.5;
    let corner = vec2<i32>(floor(coord));
    let weight = fract(coord);
    let mask = extent - 1;
    let a = textureLoad(cascades, corner & mask, layer, mip);
    let b = textureLoad(cascades, (corner + vec2(1, 0)) & mask, layer, mip);
    let c = textureLoad(cascades, (corner + vec2(0, 1)) & mask, layer, mip);
    let d = textureLoad(cascades, (corner + 1) & mask, layer, mip);
    return mix(mix(a, b, weight.x), mix(c, d, weight.x), weight.y);
}

