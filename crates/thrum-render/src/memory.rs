//! GPU memory by the part of the engine that made it, for a tool that asks where it went.
//!
//! The renderer accounts for its own targets, and each scene contribution for its own resources
//! through [`crate::contribution::SceneContribution::memory`]. Sizes are the texels and buffer
//! bytes asked for, without the driver's padding. What the parts add up to can be set against
//! [`crate::capabilities::DeviceCapabilities::resident_device_bytes`], so what nobody counted shows.

use std::collections::HashSet;

/// What one owner holds.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct MemoryHeld {
    /// Who holds it, in plain words, such as `cooked models`.
    pub owner: String,
    /// Named parts, in bytes.
    pub parts: Vec<(String, u64)>,
    /// What the parts leave out, or why there are none.
    pub missing: Option<String>,
}

impl MemoryHeld {
    /// An owner that cannot say what it holds, and why.
    #[must_use]
    pub fn unknown(owner: impl Into<String>, reason: impl Into<String>) -> Self {
        Self {
            owner: owner.into(),
            parts: Vec::new(),
            missing: Some(reason.into()),
        }
    }

    /// The bytes of every part.
    #[must_use]
    pub fn bytes(&self) -> u64 {
        self.parts.iter().map(|(_, bytes)| bytes).sum()
    }
}

/// Adds up one owner's textures and buffers, each once however many views or slots hold it.
#[derive(Debug, Default)]
pub struct MemoryTally {
    textures: HashSet<wgpu::Texture>,
    buffers: HashSet<wgpu::Buffer>,
    parts: Vec<(String, u64)>,
}

impl MemoryTally {
    /// Count a texture under `part`. A memoryless attachment holds nothing.
    pub fn texture(&mut self, part: &str, texture: &wgpu::Texture) {
        if !texture
            .usage()
            .contains(wgpu::TextureUsages::TRANSIENT_ATTACHMENT)
            && self.textures.insert(texture.clone())
        {
            self.bytes(part, texture_bytes(texture));
        }
    }

    /// Count a buffer under `part`.
    pub fn buffer(&mut self, part: &str, buffer: &wgpu::Buffer) {
        if self.buffers.insert(buffer.clone()) {
            self.bytes(part, buffer.size());
        }
    }

    /// Count bytes that are already known.
    pub fn bytes(&mut self, part: &str, bytes: u64) {
        match self.parts.iter_mut().find(|(name, _)| name == part) {
            Some((_, held)) => *held += bytes,
            None => self.parts.push((part.to_owned(), bytes)),
        }
    }

    /// The account, under its owner's name.
    #[must_use]
    pub fn finish(self, owner: impl Into<String>, missing: Option<&str>) -> MemoryHeld {
        MemoryHeld {
            owner: owner.into(),
            parts: self.parts,
            missing: missing.map(str::to_owned),
        }
    }
}

/// Texel storage of every level, layer and sample, without padding.
pub(crate) fn texture_bytes(texture: &wgpu::Texture) -> u64 {
    let format = texture.format();
    let (width, height) = format.block_dimensions();
    let block = match format.block_copy_size(None) {
        Some(bytes) => bytes,
        // The two formats that have no single copy size are the packed depth and stencil ones.
        None if format == wgpu::TextureFormat::Depth32FloatStencil8 => 5,
        None => 4,
    };
    (0..texture.mip_level_count())
        .map(|level| {
            let extent = texture.size().mip_level_size(level, texture.dimension());
            u64::from(extent.width.div_ceil(width))
                * u64::from(extent.height.div_ceil(height))
                * u64::from(extent.depth_or_array_layers)
        })
        .sum::<u64>()
        * u64::from(texture.sample_count())
        * u64::from(block)
}

/// Join accounts that name the same owner, in the order the owners first appear.
pub(crate) fn join(accounts: impl IntoIterator<Item = MemoryHeld>) -> Vec<MemoryHeld> {
    let mut joined: Vec<MemoryHeld> = Vec::new();
    for account in accounts {
        match joined.iter_mut().find(|held| held.owner == account.owner) {
            Some(held) => {
                held.parts.extend(account.parts);
                held.missing = match (held.missing.take(), account.missing) {
                    (Some(left), Some(right)) if left != right => Some(format!("{left}; {right}")),
                    (left, right) => left.or(right),
                };
            }
            None => joined.push(account),
        }
    }
    joined
}

#[cfg(test)]
mod tests {
    use super::{MemoryHeld, MemoryTally, join};

    #[test]
    fn one_part_adds_up_and_one_owner_is_listed_once() {
        let mut tally = MemoryTally::default();
        tally.bytes("positions", 12);
        tally.bytes("indices", 6);
        tally.bytes("positions", 12);
        let models = tally.finish("cooked models", None);
        assert_eq!(models.bytes(), 30);
        assert_eq!(models.parts[0], ("positions".to_owned(), 24));
        let silent = MemoryHeld::unknown("a boat", "it keeps no account");
        let joined = join([models.clone(), silent.clone(), models]);
        assert_eq!(joined.len(), 2);
        assert_eq!(joined[0].bytes(), 60);
        assert_eq!(joined[1], silent);
        assert_eq!(silent.bytes(), 0);
    }
}
