struct Params {
    time: vec4<u32>, // loop fraction, long count, query count, packed dispatch band indices
    physical: vec4<f32>, // choppiness, number of wind bands, rebuild long cache, unused
    lengths: vec4<f32>,
    levels: array<vec4<f32>, 8>, // local origin x/z, texel width, max k
}

fn dispatch_band(index: u32, packed: u32) -> u32 {
    return (packed >> (2u * index)) & 3u;
}
