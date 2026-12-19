//! Logical mip bytes of sampled textures, for the opt-in draw residency statistic.

/// Unpadded bytes of every mip level of a sampled colour texture: each level's extent rounded up
/// to whole format blocks, times its array layers, or its own shrinking depth for a volume.
pub(crate) fn mip_chain_bytes(
    format: wgpu::TextureFormat,
    size: wgpu::Extent3d,
    dimension: wgpu::TextureDimension,
    mip_levels: u32,
) -> u64 {
    let (block_width, block_height) = format.block_dimensions();
    let block_bytes = u64::from(
        format
            .block_copy_size(None)
            .expect("sampled colour texture"),
    );
    (0..mip_levels)
        .map(|level| {
            let extent = size.mip_level_size(level, dimension);
            u64::from(extent.width.div_ceil(block_width))
                * u64::from(extent.height.div_ceil(block_height))
                * u64::from(extent.depth_or_array_layers)
                * block_bytes
        })
        .sum()
}

pub(crate) fn texture_bytes(texture: &wgpu::Texture) -> u64 {
    mip_chain_bytes(
        texture.format(),
        texture.size(),
        texture.dimension(),
        texture.mip_level_count(),
    )
}

/// Sum each distinct underlying texture once, however many roles, views or batches bind it.
/// Equal-sized distinct identities each cost their full size. Linear in bindings plus the
/// distinct textures' mip levels.
pub(crate) fn distinct_bytes<K: std::hash::Hash + Eq>(
    bindings: impl IntoIterator<Item = K>,
    bytes: impl Fn(&K) -> u64,
) -> u64 {
    let mut counted = std::collections::HashSet::new();
    bindings
        .into_iter()
        .filter_map(|binding| {
            if counted.contains(&binding) {
                return None;
            }
            let size = bytes(&binding);
            counted.insert(binding);
            Some(size)
        })
        .sum()
}

#[cfg(test)]
mod tests;
