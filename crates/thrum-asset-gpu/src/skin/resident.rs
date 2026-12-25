//! Admission and staged immutable geometry for a skinned resident.
use std::sync::{Arc, OnceLock};

use thrum_animation::cloth::Garment;
use thrum_asset::animation::{ClothLevel, ClothRig, SkinVertex, SkinnedProduct};

use super::limbs::Limbs;
use crate::staging::{Bytes, Records, StagingPlan};

pub(crate) struct Resident {
    pub(crate) product: Arc<SkinnedProduct>,
    vertices: Vertexes,
    /// The cloths of the skin.
    pub(crate) garments: Vec<Arc<Garment>>,
    /// The vertices of a body whose cloths swing.
    worn: Option<Vertexes>,
    /// The same as records, for whoever asks where one of them is. Made when first asked.
    worn_records: OnceLock<Option<Vec<SkinVertex>>>,
    pub(crate) indices: wgpu::Buffer,
    pub(crate) vertex_count: u32,
    pub(crate) count: u32,
    /// The locomotion set admitted for the skeleton, for placements posed from committed motion.
    pub(crate) locomotion: Option<Arc<thrum_animation::Locomotion>>,
}

/// What a draw reads of a skin's vertices.
struct Vertexes {
    plain: wgpu::Buffer,
    /// With the texture coordinates of the model's own materials, when those are not the vertices'
    /// own.
    material: Option<wgpu::Buffer>,
    /// What each joint moves, and each point of a cloth that swings.
    limbs: Limbs,
}

impl Vertexes {
    fn wearing(&self, own: bool) -> &wgpu::Buffer {
        match &self.material {
            Some(vertices) if own => vertices,
            _ => &self.plain,
        }
    }
}

/// The skin's vertices where those of its cloths follow points instead of joints. A pose then goes
/// on after its joints with one row of frames for each cloth's full net.
fn worn(product: &SkinnedProduct, garments: &[Arc<Garment>]) -> Option<Vec<SkinVertex>> {
    let skin = product.skin();
    let mut vertices = skin.vertices().to_vec();
    let mut first = product.skeleton().joints().len();
    let mut swings = false;
    for garment in garments {
        let rig = garment.rig();
        let drawn = ClothRig::drawn(skin, rig.submeshes())?;
        for (vertex, share) in drawn.into_iter().zip(rig.shares(ClothLevel::Full)) {
            let vertex = &mut vertices[vertex as usize];
            let base = u32::try_from(first).ok()?;
            vertex.joints = share.points.map(|point| base + u32::from(point));
            vertex.weights = share
                .weights
                .map(|weight| f32::from(weight) / f32::from(u16::MAX));
            swings = true;
        }
        first += rig.points(ClothLevel::Full);
    }
    swings.then_some(vertices)
}

/// The product's own vertices.
struct Vertices(Arc<SkinnedProduct>);

/// The product's own indices.
struct Indices(Arc<SkinnedProduct>);

impl Bytes for Vertices {
    fn bytes(&self) -> &[u8] {
        bytemuck::cast_slice(self.0.skin().vertices())
    }
}

impl Bytes for Indices {
    fn bytes(&self) -> &[u8] {
        bytemuck::cast_slice(self.0.skin().indices())
    }
}

impl Resident {
    pub(crate) fn stage(
        device: &wgpu::Device,
        plan: &mut StagingPlan,
        product: SkinnedProduct,
        locomotion: Option<Arc<thrum_animation::Locomotion>>,
        garments: Vec<Arc<Garment>>,
    ) -> Result<Self, &'static str> {
        let product = Arc::new(product);
        let vertex_count =
            u32::try_from(product.skin().vertices().len()).map_err(|_| "skin vertex count")?;
        let count =
            u32::try_from(product.skin().indices().len()).map_err(|_| "skin index count")?;
        let buffer = |plan: &mut StagingPlan, bytes: Arc<dyn Bytes>, label, usage| {
            let size = bytes.bytes().len() as u64;
            if size > device.limits().max_buffer_size {
                return Err("skin exceeds device buffer limit");
            }
            let buffer = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(label),
                size,
                usage: usage | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            plan.buffer(bytes, buffer.clone());
            Ok(buffer)
        };
        let vertex_usage = wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::STORAGE;
        let plain: Arc<dyn Bytes> = Arc::new(Vertices(Arc::clone(&product)));
        let skin = product.skin();
        let mut vertices = |plain, records: &[SkinVertex]| {
            let material = skin.material_uvs().map(|uvs| {
                let vertices = records.iter().zip(uvs);
                let records: Vec<_> = vertices
                    .map(|(&vertex, &uv)| SkinVertex { uv, ..vertex })
                    .collect();
                let records = Arc::new(Records(records));
                buffer(plan, records, "cooked skin material vertices", vertex_usage)
            });
            Ok::<_, &'static str>(Vertexes {
                plain: buffer(plan, plain, "cooked skin vertices", vertex_usage)?,
                material: material.transpose()?,
                limbs: Limbs::of(records),
            })
        };
        let own = vertices(plain, skin.vertices())?;
        let worn = worn(&product, &garments)
            .map(|records| vertices(Arc::new(Records(records.clone())), &records))
            .transpose()?;
        let indices = buffer(
            plan,
            Arc::new(Indices(Arc::clone(&product))),
            "cooked skin indices",
            wgpu::BufferUsages::INDEX,
        )?;
        Ok(Self {
            vertices: own,
            worn,
            worn_records: OnceLock::new(),
            garments,
            product,
            indices,
            vertex_count,
            count,
            locomotion,
        })
    }
    /// The vertices a draw reads: a model wearing its `own` materials may use texture coordinates
    /// that textures named by a caller do not.
    pub(crate) fn vertices_for(&self, own: bool) -> &wgpu::Buffer {
        self.vertices.wearing(own)
    }

    /// The same of a body whose cloths swing.
    pub(crate) fn worn_vertices_for(&self, own: bool) -> &wgpu::Buffer {
        self.worn.as_ref().unwrap_or(&self.vertices).wearing(own)
    }

    /// The vertices of a body whose cloths swing, where each follows what a pose of it holds.
    pub(crate) fn worn_records(&self) -> &[SkinVertex] {
        let records = self
            .worn_records
            .get_or_init(|| worn(&self.product, &self.garments));
        let own = || self.product.skin().vertices();
        records.as_deref().unwrap_or_else(own)
    }

    /// What each joint moves.
    pub(crate) fn limbs(&self) -> &Limbs {
        &self.vertices.limbs
    }

    /// The same of a body whose cloths swing, and then what each point of a cloth moves.
    pub(crate) fn worn_limbs(&self) -> &Limbs {
        &self.worn.as_ref().unwrap_or(&self.vertices).limbs
    }

    /// The points of its cloths' full nets, or none when nothing of it swings.
    pub(crate) fn cloth_points(&self) -> usize {
        let points = |garment: &Arc<Garment>| garment.rig().points(ClothLevel::Full);
        self.garments.iter().map(points).sum()
    }
}
