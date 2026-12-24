//! Bounded asynchronous readback of an offscreen target's display output.

use std::sync::mpsc::{self, Receiver, TryRecvError};

use super::{OffscreenTarget, RenderError, depth_plane::DepthReadback};
mod copy_timing;
pub(crate) use copy_timing::CopyTiming;

/// Prepared engine texture copied by the submitted-image tap.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum CaptureSource {
    /// Final tone-mapped, sRGB-encoded RGBA8 engine output.
    #[default]
    Sdr,
    /// Display-linear RGBA16Float copied from the written EDR drawable.
    Edr,
    /// Pre-tone scene-linear RGBA16Float, including the prepared star composite.
    SceneLinear,
    /// Labelled copy/select diagnostic output, never an ordinary scene baseline.
    NativeOutput,
    /// Labelled copy/select next history for this submitted candidate.
    NativeHistory,
}

impl CaptureSource {
    /// Stored bytes per pixel, including alpha.
    #[must_use]
    pub const fn bytes_per_pixel(self) -> u32 {
        match self {
            Self::Sdr => 4,
            Self::Edr | Self::SceneLinear | Self::NativeOutput | Self::NativeHistory => 8,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct CaptureLayout {
    pub(super) extent: [u32; 2],
    pub(super) row_bytes: u32,
}

impl CaptureLayout {
    pub(super) fn new(
        extent: [u32; 2],
        source: CaptureSource,
        limits: &wgpu::Limits,
    ) -> Result<Self, RenderError> {
        let [width, height] = extent;
        let alignment = wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
        if width == 0 || height == 0 || width.max(height) > limits.max_texture_dimension_2d {
            return Err(RenderError::TargetExtent);
        }
        let row_bytes = width
            .checked_mul(source.bytes_per_pixel())
            .and_then(|value| value.checked_add(alignment - 1))
            .map(|value| value / alignment * alignment)
            .ok_or(RenderError::TargetExtent)?;
        if u64::from(row_bytes)
            .checked_mul(u64::from(height))
            .and_then(|bytes| bytes.checked_add(super::exposure::SAMPLE_BYTES))
            .is_none_or(|bytes| bytes > limits.max_buffer_size)
        {
            return Err(RenderError::TargetExtent);
        }
        Ok(Self { extent, row_bytes })
    }
}

/// One bounded asynchronous raw pixel readback slot, reusable after collection.
/// The prepared source determines the stored format and bytes per pixel.
pub struct PixelReadback {
    pub(super) source: CaptureSource,
    pub(super) exposure_words: Option<[u32; 8]>,
    pub(super) has_exposure: bool,
    pub(super) buffer: wgpu::Buffer,
    pub(super) generation: u64,
    pub(super) extent: [u32; 2],
    pub(super) row_bytes: u32,
    pub(crate) copy_timing: Option<CopyTiming>,
    copy_timing_requested: bool,
    pub(super) resolving_copy_timing: bool,
    pub(super) pending: Option<Receiver<Result<(), wgpu::BufferAsyncError>>>,
    /// Where the same submission's depth goes, when the capture asked for it.
    depth: Option<DepthReadback>,
}
impl PixelReadback {
    /// Copy the submission's opaque depth beside its pixels.
    pub(crate) fn with_depth(mut self, device: &wgpu::Device, extent: [u32; 2]) -> Self {
        self.depth = Some(DepthReadback::new(device, extent));
        self
    }

    pub(super) fn depth_buffer(&self) -> Option<wgpu::Buffer> {
        self.depth.as_ref().map(|depth| depth.buffer.clone())
    }

    pub(super) fn depth_recorded(
        &mut self,
        encoder: &wgpu::CommandEncoder,
        drawn: [u32; 2],
        camera: super::RasterCamera,
    ) {
        if let Some(depth) = &mut self.depth {
            depth.recorded(encoder, drawn, camera);
        }
    }

    /// The submission's depth, once: ready when its pixels are, or soon after.
    pub(crate) fn try_collect_depth(
        &mut self,
    ) -> Result<std::task::Poll<Option<super::DepthPlane>>, RenderError> {
        match &mut self.depth {
            None => Ok(std::task::Poll::Ready(None)),
            Some(depth) => Ok(depth
                .try_collect()?
                .map_or(std::task::Poll::Pending, |plane| {
                    std::task::Poll::Ready(Some(plane))
                })),
        }
    }

    pub(crate) fn exposure_gpu_words(&self) -> Option<[u32; 8]> {
        self.exposure_words
    }

    pub(crate) fn set_copy_timing_requested(&mut self, requested: bool) {
        self.copy_timing_requested = requested;
    }

    pub(crate) fn cancel_unsubmitted(&mut self) {
        // The caller has dropped the unsubmitted encoder. Its deferred map
        // action never ran, so there is no GPU mapping to unmap or wait for.
        self.pending = None;
        if let Some(depth) = &mut self.depth {
            depth.cancel();
        }
        if let Some(timer) = &mut self.copy_timing {
            let _ = timer.timings.discard_unsubmitted(self.generation);
        }
    }
    pub(super) fn check_target(&self, target: &OffscreenTarget) -> Result<(), RenderError> {
        if self.pending.is_some() {
            return Err(RenderError::Readback);
        }
        if self.generation != target.generation
            || self.extent != target.capture_extent()
            || self.row_bytes != target.capture_layout.row_bytes
            || self.source != target.capture_source
        {
            return Err(RenderError::StaleTarget);
        }
        Ok(())
    }

    pub(super) fn copy_into(
        &mut self,
        encoder: &mut wgpu::CommandEncoder,
        target: &OffscreenTarget,
        exposure: Option<&wgpu::Buffer>,
        native: Option<&super::NativeFrame>,
    ) -> Result<(), RenderError> {
        let texture = match self.source {
            CaptureSource::Sdr => target
                .textures
                .texture(&target.ids.output)
                .ok_or(RenderError::GraphPassMismatch)?,
            CaptureSource::Edr => return Err(RenderError::GraphPassMismatch),
            CaptureSource::SceneLinear => target
                .textures
                .texture(&target.ids.scene)
                .ok_or(RenderError::GraphPassMismatch)?,
            CaptureSource::NativeOutput => target
                .native
                .as_ref()
                .ok_or(RenderError::GraphPassMismatch)?
                .output(),
            CaptureSource::NativeHistory => native
                .and_then(super::NativeFrame::history)
                .ok_or(RenderError::GraphPassMismatch)?,
        };
        self.copy_texture(encoder, texture, exposure)
    }

    pub(crate) fn copy_texture(
        &mut self,
        encoder: &mut wgpu::CommandEncoder,
        texture: &wgpu::Texture,
        exposure: Option<&wgpu::Buffer>,
    ) -> Result<(), RenderError> {
        if self.extent != [texture.width(), texture.height()] {
            return Err(RenderError::TargetExtent);
        }
        let mut timer = self
            .copy_timing
            .as_mut()
            .filter(|_| self.copy_timing_requested);
        if let Some(timer) = &mut timer {
            timer.marker(self.generation, encoder, &self.buffer, false)?;
        }
        encoder.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo {
                texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::TexelCopyBufferInfo {
                buffer: &self.buffer,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(self.row_bytes),
                    rows_per_image: Some(self.extent[1]),
                },
            },
            wgpu::Extent3d {
                width: self.extent[0],
                height: self.extent[1],
                depth_or_array_layers: 1,
            },
        );
        let pixel_bytes = u64::from(self.row_bytes) * u64::from(self.extent[1]);
        self.has_exposure = exposure.is_some();
        if let Some(exposure) = exposure {
            encoder.copy_buffer_to_buffer(
                exposure,
                0,
                &self.buffer,
                pixel_bytes,
                super::exposure::SAMPLE_BYTES,
            );
        } else {
            encoder.clear_buffer(
                &self.buffer,
                pixel_bytes,
                Some(super::exposure::SAMPLE_BYTES),
            );
        }
        if let Some(timer) = timer {
            timer.marker(self.generation, encoder, &self.buffer, true)?;
        }
        let (send, receive) = mpsc::channel();
        encoder.map_buffer_on_submit(&self.buffer, wgpu::MapMode::Read, .., move |result| {
            let _ = send.send(result);
        });
        self.pending = Some(receive);
        Ok(())
    }

    pub(crate) fn new(
        device: &wgpu::Device,
        generation: u64,
        extent: [u32; 2],
        source: CaptureSource,
        row_bytes: u32,
        label: &str,
    ) -> Self {
        Self {
            source,
            exposure_words: None,
            has_exposure: false,
            buffer: device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(label),
                size: u64::from(row_bytes) * u64::from(extent[1]) + super::exposure::SAMPLE_BYTES,
                usage: wgpu::BufferUsages::COPY_DST
                    | wgpu::BufferUsages::MAP_READ
                    | if device
                        .features()
                        .contains(wgpu::Features::MAPPABLE_PRIMARY_BUFFERS)
                    {
                        wgpu::BufferUsages::COPY_SRC
                    } else {
                        wgpu::BufferUsages::empty()
                    },
                mapped_at_creation: false,
            }),
            generation,
            extent,
            row_bytes,
            pending: None,
            depth: None,
            copy_timing: None,
            copy_timing_requested: false,
            resolving_copy_timing: false,
        }
    }
    pub(crate) fn finish_copy_timing(
        &mut self,
        encoder: &wgpu::CommandEncoder,
    ) -> Result<(), RenderError> {
        if self.copy_timing_requested
            && let Some(timer) = &mut self.copy_timing
        {
            timer.timings.finish_render(self.generation, encoder)?;
        }
        self.resolving_copy_timing = false;
        Ok(())
    }
    pub(crate) fn copy_timing_ready_to_resolve(&self) -> bool {
        self.copy_timing_requested
            && !self.resolving_copy_timing
            && self
                .copy_timing
                .as_ref()
                .is_some_and(|timer| timer.timings.ready_to_resolve())
    }
    pub(crate) fn resolve_copy_timing(
        &mut self,
        encoder: &mut wgpu::CommandEncoder,
    ) -> Result<(), RenderError> {
        if self.copy_timing_ready_to_resolve() {
            self.resolving_copy_timing = self
                .copy_timing
                .as_mut()
                .expect("ready timer")
                .timings
                .resolve_if_ready(self.generation, encoder)?;
        }
        Ok(())
    }
    pub(crate) fn copy_duration(&mut self) -> Result<std::task::Poll<Option<f64>>, RenderError> {
        let Some(timer) = self
            .copy_timing
            .as_mut()
            .filter(|_| self.copy_timing_requested)
        else {
            return Ok(std::task::Poll::Ready(None));
        };
        Ok(timer.collect(self.generation)?.map(Some))
    }
    /// Nonblocking collection, removing row padding. The caller polls the device.
    /// # Errors
    /// Refuses stale generations, failed mapping or a disconnected completion callback.
    pub fn try_collect(&mut self, generation: u64) -> Result<Option<Vec<u8>>, RenderError> {
        let mut pixels = Vec::new();
        self.try_collect_into(generation, &mut pixels)
            .map(|ready| ready.then_some(pixels))
    }

    pub(crate) fn try_collect_into(
        &mut self,
        generation: u64,
        pixels: &mut Vec<u8>,
    ) -> Result<bool, RenderError> {
        if self.generation != generation {
            return Err(RenderError::StaleTarget);
        }
        let Some(pending) = &self.pending else {
            return Ok(false);
        };
        match pending.try_recv() {
            Err(TryRecvError::Empty) => return Ok(false),
            Err(TryRecvError::Disconnected) | Ok(Err(_)) => {
                self.pending = None;
                return Err(RenderError::Readback);
            }
            Ok(Ok(())) => {}
        }
        self.pending = None;
        let mapped = self
            .buffer
            .slice(..)
            .get_mapped_range()
            .map_err(|_| RenderError::Readback)?;
        pixels.clear();
        pixels.reserve(
            self.extent[0] as usize
                * self.extent[1] as usize
                * self.source.bytes_per_pixel() as usize,
        );
        let pixel_bytes = self.row_bytes as usize * self.extent[1] as usize;
        self.exposure_words = self.has_exposure.then(|| {
            std::array::from_fn(|index| {
                let offset = pixel_bytes + index * 4;
                u32::from_le_bytes(
                    mapped[offset..offset + 4]
                        .try_into()
                        .expect("complete exposure word"),
                )
            })
        });
        for row in mapped[..pixel_bytes].chunks_exact(self.row_bytes as usize) {
            pixels.extend_from_slice(
                &row[..self.extent[0] as usize * self.source.bytes_per_pixel() as usize],
            );
        }
        drop(mapped);
        self.buffer.unmap();
        Ok(true)
    }
}

#[cfg(test)]
mod tests;
