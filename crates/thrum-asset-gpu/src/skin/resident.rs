//! Admission and staged immutable geometry for a skinned resident.
use std::sync::Arc;

use thrum_asset::animation::{SkinVertex, SkinnedProduct};

use crate::staging::{Bytes, Records, StagingPlan};

pub(crate) struct Resident {
    pub(crate) product: Arc<SkinnedProduct>,
    vertices: wgpu::Buffer,
    /// The vertices with the texture coordinates of the model's own materials, when those are
    /// not the vertices' own.
    material_vertices: Option<wgpu::Buffer>,
    pub(crate) indices: wgpu::Buffer,
    pub(crate) vertex_count: u32,
    pub(crate) count: u32,
    /// What each joint moves.
    pub(crate) limbs: super::limbs::Limbs,
    /// The locomotion set admitted for the skeleton, for placements posed from committed motion.
    pub(crate) locomotion: Option<Arc<thrum_animation::Locomotion>>,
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
        let vertices = buffer(
            plan,
            Arc::new(Vertices(Arc::clone(&product))),
            "cooked skin vertices",
            vertex_usage,
        )?;
        let skin = product.skin();
        let material_vertices = skin
            .material_uvs()
            .map(|uvs| {
                let vertices = skin.vertices().iter().zip(uvs);
                let records: Vec<_> = vertices
                    .map(|(&vertex, &uv)| SkinVertex { uv, ..vertex })
                    .collect();
                let records = Arc::new(Records(records));
                buffer(plan, records, "cooked skin material vertices", vertex_usage)
            })
            .transpose()?;
        let indices = buffer(
            plan,
            Arc::new(Indices(Arc::clone(&product))),
            "cooked skin indices",
            wgpu::BufferUsages::INDEX,
        )?;
        Ok(Self {
            limbs: super::limbs::Limbs::of(skin, product.skeleton().joints().len()),
            product,
            vertices,
            material_vertices,
            indices,
            vertex_count,
            count,
            locomotion,
        })
    }
    /// The vertices a draw reads: a model wearing its `own` materials may use texture coordinates
    /// that textures named by a caller do not.
    pub(crate) fn vertices_for(&self, own: bool) -> &wgpu::Buffer {
        match &self.material_vertices {
            Some(vertices) if own => vertices,
            _ => &self.vertices,
        }
    }
}
