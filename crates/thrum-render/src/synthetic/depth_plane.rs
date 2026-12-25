//! The nearest opaque surface of every pixel of one submitted picture, read back with its camera.

use std::sync::mpsc::{self, Receiver, TryRecvError};

use glam::{DMat4, DVec3, Mat4, Vec3};

use super::{RenderError, SyntheticView};

/// The camera one submission rasterized with, sub-pixel offset included.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct RasterCamera {
    /// Clip space to metres from the camera.
    clip_to_offset: DMat4,
    position: DVec3,
}

impl RasterCamera {
    pub(crate) fn of(view: &SyntheticView) -> Self {
        Self::looking(view.camera_position(), view.raster_projection())
    }

    /// The camera at a place, with its world to clip matrix.
    pub(crate) fn looking(position: [f32; 3], view_proj: Mat4) -> Self {
        let position = Vec3::from_array(position);
        // Undoing the camera's translation first keeps the inverse precise far from the origin.
        let relative = view_proj * Mat4::from_translation(position);
        Self {
            clip_to_offset: relative.as_dmat4().inverse(),
            position: position.as_dvec3(),
        }
    }

    /// Where a stored depth lies in the world, and how far from the camera, at a place in
    /// normalized device coordinates.
    pub(crate) fn surface(&self, [x, y]: [f64; 2], depth: f32) -> SurfacePoint {
        let clip = DVec3::new(x, y, f64::from(depth));
        let offset = self.clip_to_offset.project_point3(clip);
        SurfacePoint {
            world: (self.position + offset).to_array(),
            distance: offset.length(),
            depth,
        }
    }
}

/// Where the camera's nearest opaque surface is at one pixel.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SurfacePoint {
    /// Position in the world, in metres.
    pub world: [f64; 3],
    /// Distance from the camera, in metres.
    pub distance: f64,
    /// Stored depth: one at the near plane, towards zero far away.
    pub depth: f32,
}

/// Opaque depth over one submitted picture's scene pixels.
#[derive(Clone, Debug, PartialEq)]
pub struct DepthPlane {
    /// Pixels across and down that the scene was drawn on, which reconstruction may then enlarge.
    pub extent: [u32; 2],
    values: Vec<f32>,
    camera: RasterCamera,
}

impl DepthPlane {
    /// Stored depth at a scene pixel: one at the near plane, and zero where nothing opaque was drawn.
    #[must_use]
    pub fn stored(&self, [x, y]: [u32; 2]) -> Option<f32> {
        let [width, height] = self.extent;
        (x < width && y < height).then(|| self.values[(y * width + x) as usize])
    }

    /// The surface at a scene pixel, or `None` where the sky shows.
    #[must_use]
    pub fn surface(&self, pixel: [u32; 2]) -> Option<SurfacePoint> {
        let stored = self.stored(pixel)?;
        if stored <= 0.0 {
            return None;
        }
        let [x, y] = pixel.map(f64::from);
        let [width, height] = self.extent.map(f64::from);
        let clip = [
            (x + 0.5) / width * 2.0 - 1.0,
            1.0 - (y + 0.5) / height * 2.0,
        ];
        Some(self.camera.surface(clip, stored))
    }
}

/// The buffer one submission copies its depth into.
pub(crate) struct DepthReadback {
    pub(super) buffer: wgpu::Buffer,
    extent: [u32; 2],
    bytes_per_row: u32,
    drawn: [u32; 2],
    camera: Option<RasterCamera>,
    pending: Option<Receiver<Result<(), wgpu::BufferAsyncError>>>,
}

impl DepthReadback {
    pub(super) fn new(device: &wgpu::Device, extent: [u32; 2]) -> Self {
        let bytes_per_row = (extent[0] * 4).next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
        Self {
            buffer: device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("submitted depth readback"),
                size: u64::from(bytes_per_row) * u64::from(extent[1]),
                usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
                mapped_at_creation: false,
            }),
            extent,
            bytes_per_row,
            drawn: extent,
            camera: None,
            pending: None,
        }
    }

    /// The copy was recorded: map it when `encoder` is submitted.
    pub(super) fn recorded(
        &mut self,
        encoder: &wgpu::CommandEncoder,
        drawn: [u32; 2],
        camera: RasterCamera,
    ) {
        let (send, receive) = mpsc::channel();
        encoder.map_buffer_on_submit(&self.buffer, wgpu::MapMode::Read, .., move |result| {
            // The host may have dropped the capture first.
            drop(send.send(result));
        });
        self.pending = Some(receive);
        self.camera = Some(camera);
        self.drawn = drawn;
    }

    pub(super) fn cancel(&mut self) {
        self.pending = None;
        self.camera = None;
    }

    /// The plane once the GPU has written it. `None` while it is on its way.
    pub(super) fn try_collect(&mut self) -> Result<Option<DepthPlane>, RenderError> {
        let Some(pending) = &self.pending else {
            return Err(RenderError::Readback);
        };
        match pending.try_recv() {
            Err(TryRecvError::Empty) => return Ok(None),
            Err(TryRecvError::Disconnected) | Ok(Err(_)) => {
                self.cancel();
                return Err(RenderError::Readback);
            }
            Ok(Ok(())) => {}
        }
        self.pending = None;
        let camera = self.camera.take().ok_or(RenderError::Readback)?;
        let mapped = self
            .buffer
            .slice(..)
            .get_mapped_range()
            .map_err(|_| RenderError::Readback)?;
        let [width, height] = [
            self.drawn[0].min(self.extent[0]),
            self.drawn[1].min(self.extent[1]),
        ];
        let mut values = Vec::with_capacity(width as usize * height as usize);
        for row in mapped
            .chunks_exact(self.bytes_per_row as usize)
            .take(height as usize)
        {
            values.extend(
                row.as_chunks::<4>().0[..width as usize]
                    .iter()
                    .map(|bytes| f32::from_le_bytes(*bytes)),
            );
        }
        drop(mapped);
        self.buffer.unmap();
        Ok(Some(DepthPlane {
            extent: [width, height],
            values,
            camera,
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::{DepthPlane, RasterCamera};
    use crate::synthetic::SyntheticView;

    #[test]
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "the point projects inside the picture"
    )]
    fn a_pixel_goes_back_to_the_point_that_was_drawn_there() {
        let camera = [40_000.0, 12.0, -7.0];
        let view = SyntheticView::perspective(
            camera,
            [40_010.0, 10.0, -9.0],
            [0.0, 1.0, 0.0],
            1.0,
            2.0,
            0.1,
            1.0e6,
        )
        .expect("a checked view");
        let point = glam::DVec3::new(40_016.0, 9.5, -10.0);
        // Project the way the vertex shader does, relative to the camera.
        let raster = RasterCamera::of(&view);
        let clip = raster
            .clip_to_offset
            .inverse()
            .project_point3(point - raster.position);
        let extent = [2_000, 1_000];
        let pixel = [
            (f64::midpoint(clip.x, 1.0) * f64::from(extent[0])) as u32,
            ((1.0 - clip.y) * 0.5 * f64::from(extent[1])) as u32,
        ];
        let mut plane = DepthPlane {
            extent,
            values: vec![0.0; 2_000_000],
            camera: raster,
        };
        assert_eq!(plane.surface(pixel), None, "sky holds no surface");
        plane.values[(pixel[1] * extent[0] + pixel[0]) as usize] = clip.z as f32;
        let found = plane.surface(pixel).expect("a surface");
        let error = (glam::DVec3::from_array(found.world) - point).length();
        assert!(error < 0.02, "{found:?} is {error} m away");
        assert!((found.distance - (point - raster.position).length()).abs() < 0.02);
        assert_eq!(plane.stored([2_000, 0]), None);
    }
}
