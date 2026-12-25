// The land blocks that could not keep their stops, listed by the surface pass for the trace.
struct CloudRejectedBlocks {
    count: atomic<u32>,
    blocks: array<u32>,
}
@group(2) @binding(27) var<storage, read_write> land_rejected: CloudRejectedBlocks;

fn cloud_land_defer(texel: vec2<u32>) {
    let index = atomicAdd(&land_rejected.count, 1u);
    land_rejected.blocks[index] = texel.x | (texel.y << 16u);
}

// A listed block by its index, or all ones past the count.
fn cloud_land_listed(index: u32) -> vec2<u32> {
    if index >= atomicLoad(&land_rejected.count) { return vec2(0xffffffffu); }
    let packed = land_rejected.blocks[index];
    return vec2(packed & 0xffffu, packed >> 16u);
}
