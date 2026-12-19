//! Resolve and stage the texture bindings of a cooked placement publication.

use super::{
    Confirmed, GpuTexture, Loader, OpenedTexture, ResidentDetail, ResidentPlacement, Source,
    StagingPlan,
};
use crate::PlacementProducts;
use std::collections::{HashMap, hash_map::Entry};
use std::sync::Arc;
use thrum_asset::{AssetError, ContentHash, Ktx2, Ktx2Format, MeshProduct, ProductKind, Profile};

pub(super) struct OpenedPlacement {
    pub(super) products: PlacementProducts,
    pub(super) mesh: Option<MeshProduct>,
    pub(super) base_colour: Option<OpenedTexture>,
    pub(super) base_colour_mean: Option<[f32; 3]>,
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
        self.open_linear(source, "detail normal", name, confirmed, opened)
    }

    /// Open a linear RGB 2D texture with a full mip chain bound beside the base colour, such
    /// as a detail normal or an occlusion texture.
    pub(super) fn open_linear(
        &self,
        source: Source<'_>,
        role: &'static str,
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
                if product.array_layers() != 0
                    || !matches!(
                        product.format(),
                        Ktx2Format::Rgba8Unorm | Ktx2Format::Bc7Unorm | Ktx2Format::Astc4x4Unorm
                    )
                {
                    return Err(AssetError::UnsupportedTexture(
                        "detail requires a linear RGB 2D texture",
                    ));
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
        confirmed: &Confirmed,
        opened: Vec<OpenedPlacement>,
        details: &mut DetailUpload,
        textures: &mut HashMap<ContentHash, Arc<GpuTexture>>,
    ) -> Result<Vec<ResidentPlacement>, String> {
        let mut staged_meshes = HashMap::new();
        opened
            .into_iter()
            .zip(&self.config.meshes)
            .map(|(opened, placement)| {
                let OpenedPlacement {
                    products,
                    mesh,
                    base_colour,
                    base_colour_mean,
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
                    if gpu.ray_mesh.is_some() {
                        plan.ray_mesh(Arc::clone(&gpu), &placement.mesh);
                    }
                    // A pinned publication opens each distinct mesh once, so later
                    // placements of it must reuse the staged destination.
                    if self.config.pinned.is_some() || gpu.ray_mesh.is_some() {
                        staged_meshes.insert(products.mesh, Arc::clone(&gpu));
                    }
                    gpu
                };
                let base_colour = self.resident_texture(
                    plan,
                    confirmed,
                    textures,
                    products.base_colour,
                    base_colour,
                    base_colour_mean,
                )?;
                let detail = products
                    .detail_normal
                    .map(|(hash, _)| self.stage_detail(plan, confirmed, textures, details, hash))
                    .transpose()?;
                let occlusion = products
                    .occlusion_texture
                    .map(|(hash, _)| self.stage_detail(plan, confirmed, textures, details, hash))
                    .transpose()?;
                Ok(ResidentPlacement {
                    products,
                    mesh,
                    base_colour,
                    detail,
                    occlusion,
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
