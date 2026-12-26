//! A placed model's own materials: resolve the maps its product names and hold them resident.

use std::collections::HashMap;
use std::sync::Arc;

use thrum_asset::layout::Submesh;
use thrum_asset::{AssetError, ContentHash, Ktx2, ModelMaterial, ModelMaterials, Profile};

use super::placement::DetailUpload;
use super::{
    Confirmed, GpuTexture, Loader, ResidentDetail, Source, StagingPlan, mean_linear_rgb_from_ktx,
};

/// The map slots of a material, in [`ModelMaterial::maps`] order, with the name a failure gives
/// each and whether it holds sRGB colour.
const SLOTS: [(&str, bool); 4] = [
    ("colour map", true),
    ("normal map", false),
    ("surface map", false),
    ("emissive map", true),
];

/// One material with its resolved maps, before upload.
struct Opened {
    material: ModelMaterial,
    maps: [Option<ContentHash>; 4],
    mean: Option<[f32; 3]>,
}

/// A model's materials and the parts that wear them, before upload.
pub(super) struct OpenedModel {
    materials: Vec<Opened>,
    parts: Vec<(Submesh, usize)>,
    /// Profile of the last map resolved, for the texture report.
    pub(super) profile: Option<Profile>,
}

/// One material with its maps on the GPU.
#[derive(Clone)]
pub(crate) struct ResidentMaterial {
    pub(crate) material: ModelMaterial,
    maps: [Option<(ContentHash, ResidentDetail)>; 4],
    /// Mean linear colour of the base-colour map, for rays that hit the model.
    pub(crate) mean: Option<[f32; 3]>,
}

impl ResidentMaterial {
    /// Colour, normal, surface and emissive maps.
    pub(crate) fn maps(&self) -> [Option<&ResidentDetail>; 4] {
        self.maps
            .each_ref()
            .map(|map| map.as_ref().map(|(_, detail)| detail))
    }
}

/// A model's own materials, resident, and the parts that wear them.
#[derive(Clone)]
pub(crate) struct ResidentModel {
    pub(crate) materials: Arc<[ResidentMaterial]>,
    /// Each drawn index and meshlet range with its material.
    pub(crate) parts: Arc<[(Submesh, usize)]>,
}

impl ResidentModel {
    /// Every map by product, once for each material that wears it.
    pub(crate) fn products(&self) -> impl Iterator<Item = &(ContentHash, ResidentDetail)> {
        self.materials
            .iter()
            .flat_map(|material| material.maps.iter().flatten())
    }

    pub(crate) fn textures(&self) -> impl Iterator<Item = &Arc<GpuTexture>> {
        self.products().map(|(_, detail)| &detail.texture)
    }

    /// The format of the first base-colour map, or of the neutral texel without one.
    pub(crate) fn colour_format(&self) -> wgpu::TextureFormat {
        self.materials
            .iter()
            .find_map(|material| material.maps()[0])
            .map_or(wgpu::TextureFormat::Rgba8Unorm, |map| {
                map.texture.texture.format()
            })
    }
}

impl Loader {
    /// Resolve every map the model `name` wears from its own publication. `indices` and
    /// `meshlets` bound the parts, because a draw must not leave the product's arrays.
    pub(super) fn open_model(
        &self,
        source: Source<'_>,
        name: &str,
        table: &ModelMaterials,
        submeshes: &[Submesh],
        [indices, meshlets]: [usize; 2],
        confirmed: &Confirmed,
        opened: &mut HashMap<ContentHash, Option<Ktx2>>,
    ) -> Result<OpenedModel, AssetError> {
        let mut parts = Vec::with_capacity(submeshes.len());
        for (submesh, &material) in submeshes.iter().zip(table.submeshes()) {
            let within = |offset: u32, count: u32, length: usize| {
                (offset as usize)
                    .checked_add(count as usize)
                    .is_some_and(|end| end <= length)
            };
            if !within(submesh.index_offset, submesh.index_count, indices)
                || !within(submesh.meshlet_offset, submesh.meshlet_count, meshlets)
            {
                return Err(AssetError::Malformed("submesh range"));
            }
            if submesh.index_count != 0 {
                parts.push((*submesh, material as usize));
            }
        }
        let mut profile = None;
        // The models of a level share its maps, and are called after it: `village#House`.
        let level = name.split('#').next().unwrap_or(name);
        let materials = table
            .materials()
            .iter()
            .enumerate()
            .map(|(index, material)| {
                let mut maps = [None; 4];
                let mut mean = None;
                // A material no part wears needs no maps.
                if parts.iter().any(|&(_, worn)| worn == index) {
                    for (slot, map) in material.maps().into_iter().enumerate() {
                        let Some(map) = map else { continue };
                        let own = format!("{name}{map}");
                        let shared = || format!("{level}{map}");
                        let held = source.resolve(&own, &Profile::ALL).is_some();
                        let map = if held { own } else { shared() };
                        let (role, srgb) = SLOTS[slot];
                        let (hash, resolved) =
                            self.open_map(source, role, srgb, &map, confirmed, opened)?;
                        maps[slot] = Some(hash);
                        profile = Some(resolved);
                        if slot == 0 && self.rays.colours() {
                            mean = mean_colour(source, &map);
                        }
                    }
                }
                Ok(Opened {
                    material: material.clone(),
                    maps,
                    mean,
                })
            })
            .collect::<Result<_, AssetError>>()?;
        Ok(OpenedModel {
            materials,
            parts,
            profile,
        })
    }

    pub(super) fn stage_model(
        &self,
        plan: &mut StagingPlan,
        confirmed: &Confirmed,
        textures: &mut HashMap<ContentHash, Arc<GpuTexture>>,
        details: &mut DetailUpload,
        model: OpenedModel,
    ) -> Result<ResidentModel, &'static str> {
        let materials = model
            .materials
            .into_iter()
            .map(|opened| {
                let mut maps = [const { None }; 4];
                for (slot, hash) in maps.iter_mut().zip(opened.maps) {
                    if let Some(hash) = hash {
                        let map = self.stage_detail(plan, confirmed, textures, details, hash)?;
                        *slot = Some((hash, map));
                    }
                }
                Ok(ResidentMaterial {
                    material: opened.material,
                    maps,
                    mean: opened.mean,
                })
            })
            .collect::<Result<_, &'static str>>()?;
        Ok(ResidentModel {
            materials,
            parts: model.parts.into(),
        })
    }
}

/// Mean linear colour of the texture called `name`, from its uncompressed product.
fn mean_colour(source: Source<'_>, name: &str) -> Option<[f32; 3]> {
    let portable = source.resolve(name, &[Profile::Portable])?;
    let texture = Ktx2::open(source.map(&portable.product).ok()?).ok()?;
    mean_linear_rgb_from_ktx(&texture)
}
