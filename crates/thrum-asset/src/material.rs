//! A cooked model's own materials: glTF's metallic-roughness model, one for every submesh.
//!
//! The table travels inside the mesh or skin product, so a caller that names only the model finds
//! everything it needs to draw it. Maps are ordinary texture products published beside the model:
//! a map named `#0.colour` in the table of `meshes/crate` is the manifest name
//! `meshes/crate#0.colour`.

use crate::AssetError;
use crate::container::Container;
use crate::layout::{
    MATERIAL_BLEND, MATERIAL_CLAMP, MATERIAL_DOUBLE_SIDED, MATERIAL_HARD_TEXELS, MATERIAL_MASK,
    MATERIAL_MIRROR, MaterialLayout, material_tag,
};

/// How a material's alpha decides which parts of a surface exist.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum AlphaMode {
    /// Alpha is ignored.
    #[default]
    Opaque,
    /// Texels whose alpha is below the cutoff are absent; the rest are solid.
    Mask {
        /// Alpha at and above which a texel is present.
        cutoff: f32,
    },
    /// The source asks for blending with what lies behind. Thrum does not blend cooked models: it
    /// draws the material as a mask at half alpha, and the cooker names it.
    Blend,
}

impl AlphaMode {
    /// Alpha below which a texel is absent, or `None` when alpha is ignored.
    #[must_use]
    pub fn cutoff(self) -> Option<f32> {
        match self {
            Self::Opaque => None,
            Self::Mask { cutoff } => Some(cutoff),
            Self::Blend => Some(0.5),
        }
    }
}

/// What a map shows beyond its own edge.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Wrap {
    /// The map again.
    #[default]
    Repeat,
    /// The map again, every other time back to front.
    Mirror,
    /// Its last row or column of texels, stretched.
    Clamp,
}

/// How every map of one material is sampled. Maps drawn smaller than their size are always
/// smoothed, whatever the author's sampler says.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Sampling {
    /// Wrapping across U, then V.
    pub wrap: [Wrap; 2],
    /// Magnified texels keep hard edges, as pixel art wants, rather than blending.
    pub hard_texels: bool,
}

impl Sampling {
    fn flags(self) -> u32 {
        let mut flags = if self.hard_texels {
            MATERIAL_HARD_TEXELS
        } else {
            0
        };
        for (axis, wrap) in self.wrap.into_iter().enumerate() {
            flags |= match wrap {
                Wrap::Repeat => 0,
                Wrap::Mirror => MATERIAL_MIRROR[axis],
                Wrap::Clamp => MATERIAL_CLAMP[axis],
            };
        }
        flags
    }

    fn from_flags(flags: u32) -> Result<Self, AssetError> {
        let wrap = |axis: usize| match (
            flags & MATERIAL_MIRROR[axis] != 0,
            flags & MATERIAL_CLAMP[axis] != 0,
        ) {
            (false, false) => Ok(Wrap::Repeat),
            (true, false) => Ok(Wrap::Mirror),
            (false, true) => Ok(Wrap::Clamp),
            (true, true) => Err(AssetError::Malformed("material wrapping")),
        };
        Ok(Self {
            wrap: [wrap(0)?, wrap(1)?],
            hard_texels: flags & MATERIAL_HARD_TEXELS != 0,
        })
    }
}

/// One metallic-roughness material as its author wrote it.
///
/// Each map is `None` or a name to append to the model's own manifest name. Maps multiply their
/// factors: base colour and emission are sRGB, the rest linear.
#[derive(Clone, Debug, PartialEq)]
pub struct ModelMaterial {
    /// The author's name for it, or empty.
    pub name: String,
    /// Linear base-colour factor and alpha.
    pub base_colour: [f32; 4],
    /// Metalness factor, 0–1.
    pub metalness: f32,
    /// Perceptual roughness factor, 0–1.
    pub roughness: f32,
    /// Scale of the normal map's tilt.
    pub normal_scale: f32,
    /// Strength of the occlusion map, 0–1. The surface map already carries it.
    pub occlusion_strength: f32,
    /// Linear emission factor, relative to the brightness the view shows as white.
    pub emissive: [f32; 3],
    /// What alpha means.
    pub alpha: AlphaMode,
    /// Whether the back of each triangle is visible, lit with its normal turned round.
    pub double_sided: bool,
    /// How its maps are sampled.
    pub sampling: Sampling,
    /// Base colour and alpha.
    pub colour_map: Option<String>,
    /// Tangent-space normal, +X along +U and +Y towards smaller V; alpha falls from one by the tilt that
    /// smaller mips have averaged away.
    pub normal_map: Option<String>,
    /// Occlusion, roughness and metalness in red, green and blue.
    pub surface_map: Option<String>,
    /// Emission.
    pub emissive_map: Option<String>,
}

impl Default for ModelMaterial {
    /// glTF's default material: white, rough metal with no maps.
    fn default() -> Self {
        Self {
            name: String::new(),
            base_colour: [1.0; 4],
            metalness: 1.0,
            roughness: 1.0,
            normal_scale: 1.0,
            occlusion_strength: 1.0,
            emissive: [0.0; 3],
            alpha: AlphaMode::Opaque,
            double_sided: false,
            sampling: Sampling::default(),
            colour_map: None,
            normal_map: None,
            surface_map: None,
            emissive_map: None,
        }
    }
}

impl ModelMaterial {
    /// The map names, in the order colour, normal, surface, emissive.
    #[must_use]
    pub fn maps(&self) -> [Option<&str>; 4] {
        [
            &self.colour_map,
            &self.normal_map,
            &self.surface_map,
            &self.emissive_map,
        ]
        .map(Option::as_deref)
    }

    fn valid(&self) -> bool {
        let unit = |value: f32| (0.0..=1.0).contains(&value);
        self.base_colour.into_iter().all(unit)
            && unit(self.metalness)
            && unit(self.roughness)
            && unit(self.occlusion_strength)
            && self.normal_scale.is_finite()
            && self
                .emissive
                .iter()
                .all(|value| value.is_finite() && *value >= 0.0)
            && self
                .alpha
                .cutoff()
                .is_none_or(|cutoff| cutoff.is_finite() && cutoff >= 0.0)
    }
}

/// Every material a model uses and which of them each submesh wears.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ModelMaterials {
    materials: Vec<ModelMaterial>,
    submeshes: Vec<u32>,
}

/// The sections a cooker writes into a mesh or skin container.
#[derive(Clone, Debug)]
pub struct MaterialSections {
    /// Payload of [`material_tag::SUBMESH_MATERIALS`].
    pub submeshes: Vec<u32>,
    /// Payload of [`material_tag::MATERIALS`].
    pub materials: Vec<MaterialLayout>,
    /// Payload of [`material_tag::NAMES`].
    pub names: Vec<u8>,
}

impl ModelMaterials {
    /// A table of `materials` in which submesh `i` wears `materials[submeshes[i]]`.
    ///
    /// # Errors
    /// Refuses a submesh without a material and factors outside their ranges.
    pub fn new(materials: Vec<ModelMaterial>, submeshes: Vec<u32>) -> Result<Self, AssetError> {
        if submeshes
            .iter()
            .any(|&index| index as usize >= materials.len())
        {
            return Err(AssetError::Malformed("submesh material index"));
        }
        if !materials.iter().all(ModelMaterial::valid) {
            return Err(AssetError::Malformed("material factors"));
        }
        Ok(Self {
            materials,
            submeshes,
        })
    }

    pub(crate) fn read(container: &Container<'_>, submeshes: usize) -> Result<Self, AssetError> {
        let records: &[MaterialLayout] = container.slice_or_empty(material_tag::MATERIALS)?;
        if records.is_empty() {
            return Self::new(vec![ModelMaterial::default()], vec![0; submeshes]);
        }
        let indices: &[u32] = container.slice(material_tag::SUBMESH_MATERIALS)?;
        if indices.len() != submeshes {
            return Err(AssetError::Malformed("submesh material count"));
        }
        let names: &[u8] = container.slice(material_tag::NAMES)?;
        let materials = records
            .iter()
            .map(|record| from_record(record, names))
            .collect::<Result<_, _>>()?;
        Self::new(materials, indices.to_vec())
    }

    /// The table as container sections.
    #[must_use]
    pub fn sections(&self) -> MaterialSections {
        let mut names = Vec::new();
        let mut store = |text: &str| {
            let range = [names.len(), text.len()].map(|n| u32::try_from(n).unwrap_or(u32::MAX));
            names.extend_from_slice(text.as_bytes());
            range
        };
        let materials = self
            .materials
            .iter()
            .map(|material| MaterialLayout {
                base_colour: material.base_colour,
                emissive: material.emissive,
                alpha_cutoff: material.alpha.cutoff().unwrap_or(0.0),
                metalness: material.metalness,
                roughness: material.roughness,
                normal_scale: material.normal_scale,
                occlusion_strength: material.occlusion_strength,
                name: store(&material.name),
                maps: material.maps().map(|map| store(map.unwrap_or_default())),
                flags: if material.double_sided {
                    MATERIAL_DOUBLE_SIDED
                } else {
                    0
                } | match material.alpha {
                    AlphaMode::Opaque => 0,
                    AlphaMode::Mask { .. } => MATERIAL_MASK,
                    AlphaMode::Blend => MATERIAL_BLEND,
                } | material.sampling.flags(),
                reserved: 0,
            })
            .collect();
        MaterialSections {
            submeshes: self.submeshes.clone(),
            materials,
            names,
        }
    }

    /// Every material, in the table's order.
    #[must_use]
    pub fn materials(&self) -> &[ModelMaterial] {
        &self.materials
    }

    /// Each submesh's index into [`Self::materials`].
    #[must_use]
    pub fn submeshes(&self) -> &[u32] {
        &self.submeshes
    }

    /// The material submesh `index` wears.
    #[must_use]
    pub fn of_submesh(&self, index: usize) -> Option<&ModelMaterial> {
        self.materials.get(*self.submeshes.get(index)? as usize)
    }
}

fn from_record(record: &MaterialLayout, names: &[u8]) -> Result<ModelMaterial, AssetError> {
    let text = |[offset, length]: [u32; 2]| {
        let start = offset as usize;
        start
            .checked_add(length as usize)
            .and_then(|end| names.get(start..end))
            .and_then(|bytes| std::str::from_utf8(bytes).ok())
            .map(str::to_owned)
            .ok_or(AssetError::Malformed("material name"))
    };
    let mut maps = record
        .maps
        .into_iter()
        .map(|range| text(range).map(|name| if name.is_empty() { None } else { Some(name) }));
    let mut map = || maps.next().unwrap_or(Ok(None));
    Ok(ModelMaterial {
        name: text(record.name)?,
        base_colour: record.base_colour,
        metalness: record.metalness,
        roughness: record.roughness,
        normal_scale: record.normal_scale,
        occlusion_strength: record.occlusion_strength,
        emissive: record.emissive,
        alpha: match record.flags & (MATERIAL_MASK | MATERIAL_BLEND) {
            0 => AlphaMode::Opaque,
            MATERIAL_MASK => AlphaMode::Mask {
                cutoff: record.alpha_cutoff,
            },
            MATERIAL_BLEND => AlphaMode::Blend,
            _ => return Err(AssetError::Malformed("material alpha mode")),
        },
        double_sided: record.flags & MATERIAL_DOUBLE_SIDED != 0,
        sampling: Sampling::from_flags(record.flags)?,
        colour_map: map()?,
        normal_map: map()?,
        surface_map: map()?,
        emissive_map: map()?,
    })
}
