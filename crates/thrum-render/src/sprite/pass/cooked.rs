//! Resolve stable frame handles and bind a single publication's table and pages.

use std::collections::HashMap;
use std::sync::Arc;

use thrum_asset::SheetKind;

use super::{FrameInput, GpuRect, SpriteScene, frame_buffer, include_picture_frame};
use crate::error::RenderError;
use crate::sprite::SpriteSheetPublication;

#[derive(Default)]
pub(super) struct CookedFrames {
    offer: Option<Arc<SpriteSheetPublication>>,
    slots: Vec<CookedSlot>,
    pub(super) buffer: Option<wgpu::Buffer>,
    pub(super) revision: u64,
    pub(super) picture_extents: [f64; 2],
}

#[derive(Default)]
struct CookedSlot {
    view: Option<wgpu::TextureView>,
    frames: Vec<Option<FrameInput>>,
    by_name: HashMap<String, FrameInput>,
}

impl CookedSlot {
    fn register_names(&mut self, names: &[String]) {
        self.frames.extend(
            names[self.frames.len()..]
                .iter()
                .map(|name| self.by_name.get(name).copied()),
        );
    }
}

#[derive(Clone, Copy)]
pub(super) enum Missing {
    Sheet,
    Frame,
}

impl CookedFrames {
    pub(super) fn frame(&self, slot: usize, handle: u32) -> Result<FrameInput, Missing> {
        let Some(slot) = self.slots.get(slot).filter(|slot| slot.view.is_some()) else {
            return Err(Missing::Sheet);
        };
        slot.frames
            .get(handle as usize)
            .copied()
            .flatten()
            .ok_or(Missing::Frame)
    }

    /// The place of each frame in the table, and its size.
    pub(super) fn sizes(&self) -> impl Iterator<Item = (u32, [u32; 2])> {
        let frames = self.slots.iter().flat_map(|slot| slot.by_name.values());
        frames.map(|frame| (frame.index, frame.size))
    }

    pub(super) fn view(&self, slot: usize) -> Option<&wgpu::TextureView> {
        self.slots.get(slot)?.view.as_ref()
    }

    pub(super) fn generation(&self) -> Option<u64> {
        self.offer.as_ref().map(|offer| offer.generation)
    }

    pub(super) fn paint_stamp(&self) -> Option<crate::sprite::PaintStamp> {
        self.offer.as_ref().and_then(|offer| offer.paint_stamp)
    }

    pub(super) fn update(
        &mut self,
        scene: &SpriteScene,
        device: &wgpu::Device,
        generation: u64,
        embedded: &[GpuRect],
    ) -> Result<bool, RenderError> {
        if scene.cooked.is_empty() {
            return Ok(false);
        }
        let offer = scene
            .lease
            .as_ref()
            .and_then(|source| source.sheet_publication())
            .filter(|offer| offer.device_generation == generation);
        let same_offer = match (&self.offer, &offer) {
            (Some(a), Some(b)) => Arc::ptr_eq(a, b),
            (None, None) => true,
            _ => false,
        };
        if same_offer && self.slots.len() == scene.cooked.len() {
            for (slot, sheet) in self.slots.iter_mut().zip(&scene.cooked) {
                if !sheet.indexed && slot.view.is_some() {
                    slot.register_names(
                        &sheet
                            .names
                            .read()
                            .unwrap_or_else(std::sync::PoisonError::into_inner),
                    );
                }
            }
            return Ok(false);
        }
        let mut table = embedded.to_vec();
        let mut picture_extents = [0.0; 2];
        let slots = scene
            .cooked
            .iter()
            .map(|sheet| {
                let page = offer
                    .as_ref()
                    .and_then(|offer| offer.sheets.iter().find(|page| page.name == sheet.name));
                let Some(page) = page else {
                    return Ok(CookedSlot::default());
                };
                let sampling = match page.product.kind() {
                    SheetKind::Pixel => crate::sprite::SpriteSampling::Pixel,
                    SheetKind::Smooth => crate::sprite::SpriteSampling::Smooth,
                };
                let mut slot = CookedSlot {
                    view: Some(page.view.clone()),
                    ..CookedSlot::default()
                };
                // Use publication order so registering another name cannot move
                // indices for rows already packed against this frame table.
                for (name, frame) in page.product.frames() {
                    let index =
                        u32::try_from(table.len()).map_err(|_| RenderError::SpriteFrameCapacity)?;
                    table.push(GpuRect {
                        origin: frame.origin,
                        size: frame.size,
                        page: frame.page,
                        kind: sampling as u32,
                        tile: frame.tile,
                        padding: 0,
                    });
                    let input = FrameInput {
                        index,
                        size: frame.size,
                        density: page.product.density(),
                        offset: trim_offset(frame.trim, frame.pivot),
                        sampling,
                        tile: frame.tile != 0,
                    };
                    include_picture_frame(
                        &mut picture_extents,
                        input.size,
                        input.offset,
                        input.density,
                        input.tile,
                    );
                    if sheet.indexed {
                        slot.frames.push(Some(input));
                    } else {
                        slot.by_name.insert(name.to_owned(), input);
                    }
                }
                if !sheet.indexed {
                    slot.register_names(
                        &sheet
                            .names
                            .read()
                            .unwrap_or_else(std::sync::PoisonError::into_inner),
                    );
                }
                Ok(slot)
            })
            .collect::<Result<Vec<_>, RenderError>>()?;
        let limits = device.limits();
        let max = limits
            .max_storage_buffer_binding_size
            .min(limits.max_buffer_size);
        if table.len() as u64 > max / size_of::<GpuRect>() as u64 {
            return Err(RenderError::SpriteFrameCapacity);
        }
        self.buffer = Some(frame_buffer(device, &mut table));
        self.slots = slots;
        self.offer = offer;
        self.picture_extents = picture_extents;
        self.revision = self.revision.wrapping_add(1);
        Ok(true)
    }
}

#[expect(
    clippy::cast_precision_loss,
    reason = "sprite trim offsets are represented in GPU texel coordinates"
)]
fn trim_offset(trim: [u32; 2], pivot: [f32; 2]) -> [f32; 2] {
    [trim[0] as f32 - pivot[0], trim[1] as f32 - pivot[1]]
}
