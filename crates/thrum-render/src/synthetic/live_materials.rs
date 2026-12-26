//! The scene's material table, and the rows of it that change while it runs.
//!
//! The table is made once, as long as the scene's list. A changed row is a
//! queue write into it, so no pipeline, bind group or scene is made again, and
//! the values ray hits shade with come from the same copy.

use crate::abi::{MATERIAL_BYTES, MaterialRecord, TextureClasses};

use super::{PreparedSynthetic, RenderError, storage_buffer};

pub(super) struct LiveMaterials {
    buffer: wgpu::Buffer,
    /// What the GPU table holds after the writes queued so far.
    uploaded: Vec<MaterialRecord>,
    /// Reused list of the rows one update changes.
    changed: Vec<usize>,
    classes: TextureClasses,
    /// The shaders were composed with light passing through surfaces.
    translucent: bool,
    /// The shaders were composed with surfaces made by rule.
    laid: bool,
}

impl LiveMaterials {
    pub(super) fn new(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        materials: &[MaterialRecord],
        classes: TextureClasses,
        laid: bool,
    ) -> Result<Box<Self>, RenderError> {
        let mut bytes = Vec::with_capacity(size_of_val(materials));
        for material in materials {
            bytes.extend_from_slice(&pack(material, &classes, laid)?);
        }
        Ok(Box::new(Self {
            buffer: storage_buffer(
                device,
                queue,
                "synthetic materials",
                &bytes,
                size_of_val(materials) as u64,
            ),
            uploaded: materials.to_vec(),
            changed: Vec::with_capacity(materials.len()),
            translucent: materials.iter().any(transmits),
            classes,
            laid,
        }))
    }

    pub(super) fn buffer(&self) -> &wgpu::Buffer {
        &self.buffer
    }

    /// The rows as the GPU holds them.
    pub(super) fn rows(&self) -> &[MaterialRecord] {
        &self.uploaded
    }

    pub(super) fn translucent(&self) -> bool {
        self.translucent
    }

    /// Linear colour a ray hit reflects with, before any image's mean.
    pub(super) fn base_color(&self, material: u32) -> [f32; 3] {
        self.uploaded.get(material as usize).map_or(
            crate::contribution::DEFAULT_REFLECTION_COLOUR,
            |material| {
                let [red, green, blue, _] = material.base_rgba;
                [red, green, blue]
            },
        )
    }

    /// Radiance a ray hit gives off by itself, and whether that is a lamp's light.
    pub(super) fn emission(&self, material: u32) -> ([f32; 3], bool) {
        self.uploaded
            .get(material as usize)
            .map_or(([0.0; 3], false), |material| {
                let [red, green, blue, _] = material.emissive_cutoff;
                let lamp = material.flags[0] & MaterialRecord::LAMP != 0;
                ([red, green, blue], lamp)
            })
    }

    /// Queue the rows that changed, neighbours together. A row this preparation
    /// cannot shade goes back to its last valid value, and is counted.
    fn update(
        &mut self,
        queue: &wgpu::Queue,
        materials: &mut [MaterialRecord],
    ) -> Result<usize, RenderError> {
        if materials.len() != self.uploaded.len() {
            return Err(RenderError::MaterialTableCapacity);
        }
        let mut refused = 0;
        self.changed.clear();
        for (row, (material, held)) in materials.iter_mut().zip(&mut self.uploaded).enumerate() {
            if material == held {
                continue;
            }
            if pack(material, &self.classes, self.laid).is_err()
                || (transmits(material) && !self.translucent)
            {
                *material = *held;
                refused += 1;
            } else {
                *held = *material;
                self.changed.push(row);
            }
        }
        for run in self.changed.chunk_by(|row, next| row + 1 == *next) {
            let rows = run[0]..run[0] + run.len();
            queue.write_buffer(
                &self.buffer,
                (rows.start * MATERIAL_BYTES) as u64,
                bytemuck::cast_slice(&self.uploaded[rows]),
            );
        }
        Ok(refused)
    }
}

/// Encode a row this single opaque closure can shade: no flags but a lamp's, no images. Where the scene
/// has surfaces made by rule, the fields that then hold their numbers are theirs to check.
pub(super) fn pack(
    material: &MaterialRecord,
    classes: &TextureClasses,
    laid: bool,
) -> Result<[u8; MATERIAL_BYTES], RenderError> {
    if laid && super::laid::sound(material) {
        let plain = MaterialRecord {
            texture_layers: [0; 4],
            transmission: MaterialRecord::default().transmission,
            ..*material
        };
        plain.pack(classes)?;
        return Ok(bytemuck::cast(*material));
    }
    let [flags, rest @ ..] = material.flags;
    if flags & !MaterialRecord::LAMP != 0 || rest != [0; 3] || material.texture_layers != [0; 4] {
        return Err(RenderError::UnsupportedSyntheticMaterial);
    }
    Ok(material.pack(classes)?)
}

fn transmits(material: &MaterialRecord) -> bool {
    material.transmission[3] > 0.0
}

impl super::SyntheticScene {
    /// Make room for `spare` more materials while the scene runs. A spare row
    /// is a plain white one until the game samples its own.
    ///
    /// ```
    /// use thrum_render::synthetic::SyntheticScene;
    ///
    /// let mut scene = SyntheticScene::grid(1)?;
    /// let authored = scene.materials.len();
    /// scene.reserve_materials(32);
    /// assert_eq!(scene.materials.len(), authored + 32);
    /// # Ok::<(), thrum_render::error::RenderError>(())
    /// ```
    pub fn reserve_materials(&mut self, spare: usize) {
        self.materials
            .resize(self.materials.len() + spare, MaterialRecord::default());
    }
}

impl PreparedSynthetic {
    /// Upload the material rows that differ from the table on the GPU, and
    /// return how many were refused and put back.
    pub(crate) fn upload_materials(
        &mut self,
        queue: &wgpu::Queue,
        materials: &mut [MaterialRecord],
    ) -> Result<usize, RenderError> {
        self.live_materials.update(queue, materials)
    }
}
