//! The prepared material table, written while the scene runs.

use crate::abi::{MATERIAL_BYTES, MaterialRecord, TextureClasses};

use super::PreparedSynthetic;

/// The buffer the shaders read, and what it holds.
pub(super) struct LiveMaterials {
    buffer: wgpu::Buffer,
    held: Vec<MaterialRecord>,
}

impl LiveMaterials {
    pub(super) fn new(buffer: wgpu::Buffer, held: Vec<MaterialRecord>) -> Self {
        Self { buffer, held }
    }
}

impl PreparedSynthetic {
    /// Upload the material rows that differ from the table on the GPU, and return how many were
    /// refused and put back. Traced hit colours follow; the shaders were chosen for the
    /// materials of the preparation, so a row cannot start to let light through.
    pub(crate) fn upload_materials(
        &mut self,
        queue: &wgpu::Queue,
        materials: &mut [MaterialRecord],
    ) -> usize {
        let table = &mut self.live_materials;
        if materials == table.held.as_slice() {
            return 0;
        }
        let Ok(classes) = TextureClasses::defaults(self.capabilities.limits()) else {
            return materials.len();
        };
        let mut refused = 0;
        let mut packed: Vec<u8> = Vec::new();
        let mut start = 0_usize;
        let flush = |start: usize, packed: &mut Vec<u8>| {
            if !packed.is_empty() {
                queue.write_buffer(&table.buffer, (start * MATERIAL_BYTES) as u64, packed);
                packed.clear();
            }
        };
        for (row, (material, held)) in materials.iter_mut().zip(&mut table.held).enumerate() {
            if material == held {
                continue;
            }
            let plain = material.flags == [0; 4]
                && material.texture_layers == [0; 4]
                && material.transmission[3].to_bits() == held.transmission[3].to_bits();
            let Some(bytes) = plain.then(|| material.pack(&classes).ok()).flatten() else {
                *material = *held;
                refused += 1;
                continue;
            };
            *held = *material;
            self.material_base_colors[row].copy_from_slice(&material.base_rgba[..3]);
            if start + packed.len() / MATERIAL_BYTES != row {
                flush(start, &mut packed);
                start = row;
            }
            packed.extend_from_slice(&bytes);
        }
        flush(start, &mut packed);
        refused
    }
}
