// A proving-only raster replay. The real forward PSO and attachments are not instrumented.
struct RasterCounts {
    candidates: atomic<u32>,
    covered: atomic<u32>,
}
@group(2) @binding(11) var<storage, read_write> coverage_pixels: array<RasterCounts>;

@fragment fn plant_coverage(input: VertexOutput) -> @location(0) vec4<f32> {
    // A crossover tier's dissolved pixels belong to the other tier.
    if plant_dissolved(input.position.xy, input.plant_cover) { return vec4(0.0); }
    let pixel = vec2<u32>(input.position.xy);
    let at = pixel.y * 1920u + pixel.x;
    atomicAdd(&coverage_pixels[at].candidates, 1u);
    let base = textureSampleBias(base_textures, material_sampler, input.uv, 0, view.mip_bias);
    if !plant_rejected(base.a) {
        atomicAdd(&coverage_pixels[at].covered, 1u);
    }
    return vec4(0.0);
}
