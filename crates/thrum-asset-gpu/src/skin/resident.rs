//! Admission and staged immutable geometry for a skinned resident.
use std::sync::Arc;

use thrum_asset::animation::SkinnedProduct;

use crate::staging::{Bytes, StagingPlan};

pub(crate) struct Resident {
    pub(crate) product: Arc<SkinnedProduct>,
    pub(crate) vertices: wgpu::Buffer,
    pub(crate) indices: wgpu::Buffer,
    pub(crate) vertex_count: u32,
    pub(crate) count: u32,
    /// The locomotion set admitted for the skeleton, for placements posed from committed motion.
    pub(crate) locomotion: Option<Arc<thrum_animation::Locomotion>>,
}

struct Stream(Arc<SkinnedProduct>, bool);

impl Bytes for Stream {
    fn bytes(&self) -> &[u8] {
        let skin = self.0.skin();
        if self.1 {
            bytemuck::cast_slice(skin.vertices())
        } else {
            bytemuck::cast_slice(skin.indices())
        }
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
        let buffer = |plan: &mut StagingPlan, vertex, label, usage| {
            let bytes = Arc::new(Stream(Arc::clone(&product), vertex));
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
        let vertices = buffer(
            plan,
            true,
            "cooked skin vertices",
            wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::STORAGE,
        )?;
        let indices = buffer(
            plan,
            false,
            "cooked skin indices",
            wgpu::BufferUsages::INDEX,
        )?;
        Ok(Self {
            product,
            vertices,
            indices,
            vertex_count,
            count,
            locomotion,
        })
    }
}
