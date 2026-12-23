//! Optional sections that record a cooked model's own materials, shared by static meshes and
//! skins. A product cooked before these existed simply lacks them.

use bytemuck::{Pod, Zeroable};

/// Tags of the material sections.
pub mod material_tag {
    /// `u32` index into [`MATERIALS`], one per submesh.
    pub const SUBMESH_MATERIALS: [u8; 4] = *b"SMAT";
    /// [`super::MaterialLayout`] records.
    pub const MATERIALS: [u8; 4] = *b"MATL";
    /// UTF-8 material and map names, addressed by byte ranges.
    pub const NAMES: [u8; 4] = *b"MNAM";
    /// `[f32; 2]` texture coordinates of the materials' maps, one per vertex, or no section when
    /// they are the vertices' own.
    pub const UV: [u8; 4] = *b"MTUV";
}

/// [`MaterialLayout::flags`] bit: both sides of each triangle are visible.
pub const MATERIAL_DOUBLE_SIDED: u32 = 1;
/// [`MaterialLayout::flags`] bit: texels below the cutoff are absent.
pub const MATERIAL_MASK: u32 = 2;
/// [`MaterialLayout::flags`] bit: the source asked for blending.
pub const MATERIAL_BLEND: u32 = 4;
/// [`MaterialLayout::flags`] bits, across U then V: maps stretch their edge beyond 0–1.
pub const MATERIAL_CLAMP: [u32; 2] = [8, 16];
/// [`MaterialLayout::flags`] bits, across U then V: maps repeat, every other time back to front.
pub const MATERIAL_MIRROR: [u32; 2] = [32, 64];
/// [`MaterialLayout::flags`] bit: magnified texels keep hard edges.
pub const MATERIAL_HARD_TEXELS: u32 = 128;

/// One stored metallic-roughness material.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Pod, Zeroable)]
pub struct MaterialLayout {
    /// Linear base-colour factor and alpha.
    pub base_colour: [f32; 4],
    /// Linear emission factor.
    pub emissive: [f32; 3],
    /// Alpha below which a masked texel is absent.
    pub alpha_cutoff: f32,
    /// Metalness factor.
    pub metalness: f32,
    /// Perceptual roughness factor.
    pub roughness: f32,
    /// Scale of the normal map's tilt.
    pub normal_scale: f32,
    /// Strength of the occlusion map.
    pub occlusion_strength: f32,
    /// Byte range `[offset, length]` of the material's name.
    pub name: [u32; 2],
    /// Byte ranges of the colour, normal, surface and emissive map names; an empty range means
    /// the material has no such map.
    pub maps: [[u32; 2]; 4],
    /// `MATERIAL_*` bits.
    pub flags: u32,
    /// Zero.
    pub reserved: u32,
}
