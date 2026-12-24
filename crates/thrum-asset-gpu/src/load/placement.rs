//! Resolve and stage the texture bindings of a cooked placement publication.

use super::model::OpenedModel;
use super::{
    Confirmed, GpuTexture, Loader, OpenedTexture, ResidentDetail, ResidentLook, ResidentPlacement,
    Source, StagingPlan,
};
use crate::PlacementProducts;
use std::collections::{HashMap, hash_map::Entry};
use std::sync::Arc;
use thrum_asset::{AssetError, ContentHash, Ktx2, Ktx2Format, MeshProduct, ProductKind, Profile};

pub(super) struct OpenedPlacement {
    pub(super) products: PlacementProducts,
    pub(super) mesh: Option<MeshProduct>,
    pub(super) look: OpenedLook,
}

/// What a placement wears, before upload.
pub(super) enum OpenedLook {
    /// The textures its caller named: the base colour unless it is already resident, and its mean.
    Named(Option<OpenedTexture>, Option<[f32; 3]>),
    /// The model's own materials.
    Model(OpenedModel),
}

#[derive(Default)]
pub(super) struct DetailUpload {
    pub(super) opened: HashMap<ContentHash, Option<Ktx2>>,
    staged: HashMap<ContentHash, ResidentDetail>,
}

impl DetailUpload {
    pub(super) fn with_opened(opened: HashMap<ContentHash, Option<Ktx2>>) -> Self {
        Self {
            opened,
            staged: HashMap::new(),
        }
    }
}

impl Loader {
    /// Resolve within the same publication as the mesh. Validate each distinct detail once,
    /// before scheduling any copies. A confirmed detail already passed the same checks.
    pub(super) fn open_detail(
        &self,
        source: Source<'_>,
        name: &str,
        confirmed: &Confirmed,
        opened: &mut HashMap<ContentHash, Option<Ktx2>>,
    ) -> Result<(ContentHash, Profile), AssetError> {
        self.open_map(source, "detail normal", false, name, confirmed, opened)
    }

    /// Open a 2D RGB texture with a full mip chain that fills one slot of a material, such as a
    /// detail normal, an occlusion texture or one of a model's own maps. `srgb` tells a colour
    /// from linear data.
    pub(super) fn open_map(
        &self,
        source: Source<'_>,
        role: &'static str,
        srgb: bool,
        name: &str,
        confirmed: &Confirmed,
        opened: &mut HashMap<ContentHash, Option<Ktx2>>,
    ) -> Result<(ContentHash, Profile), AssetError> {
        let entry = source
            .resolve(name, self.choice.textures())
            .ok_or_else(|| self.unavailable(role, name, self.choice.textures()))?;
        if entry.kind != ProductKind::Texture {
            return Err(AssetError::Malformed("expected a 2D texture product"));
        }
        if let Entry::Vacant(slot) = opened.entry(entry.product) {
            let product = if confirmed.details.contains_key(&entry.product) {
                None
            } else {
                let product = Ktx2::open(source.map(&entry.product)?)?;
                self.check_texture(&product, false, false)?;
                let base = product.levels()[0];
                let space = match product.format() {
                    Ktx2Format::Rgba8Unorm | Ktx2Format::Bc7Unorm | Ktx2Format::Astc4x4Unorm => {
                        Some(false)
                    }
                    Ktx2Format::Rgba8Srgb | Ktx2Format::Bc7Srgb | Ktx2Format::Astc4x4Srgb => {
                        Some(true)
                    }
                    _ => None,
                };
                if product.array_layers() != 0 || space != Some(srgb) {
                    return Err(AssetError::UnsupportedTexture(if srgb {
                        "a model's colour map requires an sRGB 2D texture"
                    } else {
                        "detail requires a linear RGB 2D texture"
                    }));
                }
                if product.levels().len() != (base.width.max(base.height).ilog2() + 1) as usize {
                    return Err(AssetError::UnsupportedTexture(
                        "detail requires a complete mip chain",
                    ));
                }
                Some(product)
            };
            slot.insert(product);
        }
        Ok((entry.product, entry.profile))
    }

    pub(super) fn resident_texture(
        &self,
        plan: &mut StagingPlan,
        confirmed: &Confirmed,
        staged: &mut HashMap<ContentHash, Arc<GpuTexture>>,
        hash: ContentHash,
        opened: Option<OpenedTexture>,
        mean_override: Option<[f32; 3]>,
    ) -> Result<Arc<GpuTexture>, &'static str> {
        let texture = match staged.entry(hash) {
            Entry::Occupied(texture) => texture.into_mut(),
            Entry::Vacant(slot) => {
                slot.insert(if let Some(texture) = confirmed.textures.get(&hash) {
                    Arc::clone(texture)
                } else {
                    let mut gpu = self.stage_texture(plan, opened.ok_or("lost texture")?);
                    if gpu.mean_linear_rgb.is_none() {
                        gpu.mean_linear_rgb = mean_override;
                    }
                    Arc::new(gpu)
                })
            }
        };
        Ok(Arc::clone(texture))
    }

    pub(super) fn stage_placements(
        &self,
        plan: &mut StagingPlan,
        placements: &[&crate::MeshPlacement],
        confirmed: &Confirmed,
        opened: Vec<OpenedPlacement>,
        details: &mut DetailUpload,
        textures: &mut HashMap<ContentHash, Arc<GpuTexture>>,
    ) -> Result<Vec<ResidentPlacement>, String> {
        let mut staged_meshes = HashMap::new();
        opened
            .into_iter()
            .zip(placements)
            .map(|(opened, placement)| {
                let OpenedPlacement {
                    products,
                    mesh,
                    look,
                } = opened;
                let mesh = if let Some(mesh) = confirmed
                    .meshes
                    .get(&products.mesh)
                    .or_else(|| staged_meshes.get(&products.mesh))
                {
                    Arc::clone(mesh)
                } else {
                    let mesh = Arc::new(mesh.ok_or("lost mesh")?);
                    let gpu = Arc::new(
                        self.stage_mesh(plan, &mesh)
                            .map_err(|error| error.to_string())?,
                    );
                    if gpu.ray_structure().is_some() {
                        plan.ray_mesh(Arc::clone(&gpu), &placement.mesh);
                    }
                    // A pinned publication opens each distinct mesh once, so later
                    // placements of it must reuse the staged destination.
                    if self.config.pinned.is_some() || gpu.ray_mesh.is_some() {
                        staged_meshes.insert(products.mesh, Arc::clone(&gpu));
                    }
                    gpu
                };
                let look = match look {
                    OpenedLook::Model(model) => ResidentLook::Model(
                        self.stage_model(plan, confirmed, textures, details, model)?,
                    ),
                    OpenedLook::Named(texture, mean) => {
                        let base_colour = self.resident_texture(
                            plan,
                            confirmed,
                            textures,
                            products.base_colour,
                            texture,
                            mean,
                        )?;
                        let mut stage = |map: Option<(ContentHash, Profile)>| {
                            map.map(|(hash, _)| {
                                self.stage_detail(plan, confirmed, textures, details, hash)
                            })
                            .transpose()
                        };
                        ResidentLook::Named {
                            base_colour,
                            detail: stage(products.detail_normal)?,
                            occlusion: stage(products.occlusion_texture)?,
                        }
                    }
                };
                Ok(ResidentPlacement {
                    products,
                    mesh,
                    look,
                })
            })
            .collect()
    }

    pub(super) fn stage_detail(
        &self,
        plan: &mut StagingPlan,
        confirmed: &Confirmed,
        textures: &mut HashMap<ContentHash, Arc<GpuTexture>>,
        details: &mut DetailUpload,
        hash: ContentHash,
    ) -> Result<ResidentDetail, &'static str> {
        if let Some(detail) = confirmed
            .details
            .get(&hash)
            .or_else(|| details.staged.get(&hash))
        {
            return Ok(detail.clone());
        }
        let opened = details
            .opened
            .get_mut(&hash)
            .and_then(Option::take)
            .map(OpenedTexture::Image);
        let texture = self.resident_texture(plan, confirmed, textures, hash, opened, None)?;
        let array_view = texture.texture.create_view(&wgpu::TextureViewDescriptor {
            dimension: Some(wgpu::TextureViewDimension::D2Array),
            ..Default::default()
        });
        let detail = ResidentDetail {
            texture,
            array_view,
        };
        details.staged.insert(hash, detail.clone());
        Ok(detail)
    }
}
