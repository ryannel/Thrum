//! Pictures made up between two that were drawn, for a display that turns faster than the chip draws.
//!
//! With these on, a picture is drawn beside the drawable. MetalFX makes up what lay between it and the one
//! before, and that is shown first. The drawn one follows a refresh later, so whatever a player does is seen
//! that much later too. The interface is laid over both and never made up.
use super::{FrameError, FrameHost, FrameWorld, SceneSource, SurfaceOutput};

#[cfg(target_os = "macos")]
pub(super) use native::Between;

/// What a picture was drawn from, as far as the one before it is made up from that.
#[cfg_attr(
    not(target_os = "macos"),
    expect(dead_code, reason = "only MetalFX makes a picture up")
)]
pub(crate) struct Drawn<'a> {
    pub(crate) depth: &'a wgpu::TextureView,
    pub(crate) motion: &'a wgpu::TextureView,
    /// How many pixels of both were drawn.
    pub(crate) extent: [u32; 2],
    /// How near the camera sees, its view from top to bottom in degrees and how much wider than high that is.
    pub(crate) camera: Option<[f32; 3]>,
    /// The seconds since the picture before.
    pub(crate) seconds: f32,
    /// Whether that one says nothing about this one.
    pub(crate) reset: bool,
}

/// What a device without MetalFX has: nothing.
#[cfg(not(target_os = "macos"))]
pub(super) enum Between {}

#[cfg(not(target_os = "macos"))]
impl Between {
    pub(super) fn ready(
        _between: &mut Option<Self>,
        _device: (&super::DeviceSite, &wgpu::Queue),
        _surface: Option<&SurfaceOutput<'_>>,
    ) {
    }

    pub(super) fn canvas(&self) -> SurfaceOutput<'_> {
        match *self {}
    }

    pub(super) fn took(&self) -> std::time::Duration {
        match *self {}
    }

    pub(super) fn tally(&self, _tally: &mut crate::memory::MemoryTally) {
        match *self {}
    }

    pub(super) fn encode(
        &mut self,
        _device: (&wgpu::Device, &wgpu::Queue),
        _commands: (&mut wgpu::CommandEncoder, &mut Vec<wgpu::CommandBuffer>),
        _picture: (Drawn<'_>, u64),
        _surface: &SurfaceOutput<'_>,
        _interface: Option<&crate::sprite::interface::PreparedInterface>,
    ) -> bool {
        match *self {}
    }
}

/// Whether the player has pictures made up between those that are drawn, and what makes them.
#[derive(Default)]
pub(super) struct MakingUp {
    pub(super) on: bool,
    pub(super) by: Option<Between>,
}

impl<W: FrameWorld, V: SceneSource<W::Page>> FrameHost<W, V> {
    /// Whether this chip can make up a picture between two of this scene's.
    #[cfg_attr(
        not(target_os = "macos"),
        expect(clippy::unused_self, reason = "only MetalFX makes a picture up")
    )]
    #[must_use]
    pub fn can_make_up(&self) -> bool {
        #[cfg(target_os = "macos")]
        return matches!(self.prepared, super::PreparedRenderer::ThreeD(_))
            && crate::apple_tile::metalfx::between::Interpolator::supported(&self.device);
        #[cfg(not(target_os = "macos"))]
        false
    }

    /// Whether to make up a picture between each two from now on, where the surface has more brightness than
    /// white, as a fast display of a Mac does. A frame whose report says
    /// [`made_up`](super::DriveReport::made_up) has put that one on its surface, and is itself still to be shown,
    /// by [`show_drawn`](Self::show_drawn).
    pub fn make_up(&mut self, on: bool) {
        if on != self.making_up.on {
            self.making_up = MakingUp {
                on: on && self.can_make_up(),
                by: None,
            };
        }
    }

    /// Put the picture that the last frame drew on the surface for the refresh after the one made up.
    /// # Errors
    /// Refuses when no picture waits, or for a surface of another size.
    #[cfg_attr(
        not(target_os = "macos"),
        expect(clippy::unused_self, reason = "only MetalFX makes a picture up")
    )]
    pub fn show_drawn(&mut self, surface: &SurfaceOutput<'_>) -> Result<(), FrameError> {
        #[cfg(target_os = "macos")]
        if let Some(between) = &mut self.making_up.by {
            let mut encoder = self
                .device
                .create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
            if between.show_drawn(&mut encoder, surface, self.interface.as_deref()) {
                self.queue.submit([encoder.finish()]);
                return Ok(());
            }
        }
        let _ = surface;
        Err(FrameError::InvalidState("no drawn picture waits"))
    }
}

#[cfg(target_os = "macos")]
mod native {
    use std::{collections::VecDeque, time::Duration};

    use super::{Drawn, SurfaceOutput};
    use crate::{
        apple_tile::{
            Receipt, Texture,
            metalfx::between::{Between as Picture, Interpolator},
            record_after, texture,
        },
        binding,
        memory::MemoryTally,
        runtime::{DeviceSite, RenderPipeline},
        sprite::interface::PreparedInterface,
    };

    const COLOUR: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;
    const DEPTH: wgpu::TextureFormat = wgpu::TextureFormat::R32Float;
    const MOTION: wgpu::TextureFormat = wgpu::TextureFormat::Rg16Float;
    /// What MetalFX reads of the depth and the motion is this much smaller each way than the picture.
    const SMALLER: [u32; 2] = [2, 3];

    struct Image {
        view: wgpu::TextureView,
        raw: Texture,
    }

    impl Image {
        fn new(
            device: &wgpu::Device,
            label: &str,
            [width, height]: [u32; 2],
            format: wgpu::TextureFormat,
            also: wgpu::TextureUsages,
        ) -> Option<Self> {
            let made = device.create_texture(&wgpu::TextureDescriptor {
                label: Some(label),
                size: wgpu::Extent3d {
                    width,
                    height,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                    | wgpu::TextureUsages::TEXTURE_BINDING
                    | also,
                view_formats: &[],
            });
            Some(Self {
                raw: texture(&made)?,
                view: made.create_view(&wgpu::TextureViewDescriptor::default()),
            })
        }
    }

    /// The pictures of one surface size, and what makes one up.
    pub(in crate::runtime) struct Between {
        extent: [u32; 2],
        interpolator: Interpolator,
        /// This picture and the last, in turns.
        drawn: [Image; 2],
        made_up: Image,
        depth: Image,
        motion: Image,
        /// Which of `drawn` the next frame draws.
        next: usize,
        /// The history epoch of the picture in the other one, if it holds one.
        last: Option<u64>,
        /// Whether that picture is still to be shown.
        waits: bool,
        /// The work of the last pictures made up that may still go on, and how long one took.
        work: VecDeque<Receipt>,
        took: Duration,
        reduce: RenderPipeline,
        reduce_layout: wgpu::BindGroupLayout,
        /// The depth and the motion of each frame slot, under the motion they were bound for.
        reduce_groups: Vec<(wgpu::TextureView, wgpu::BindGroup)>,
        size: wgpu::Buffer,
        copy: RenderPipeline,
        /// The two drawn pictures, and the one made up.
        copy_groups: [wgpu::BindGroup; 3],
    }

    impl Between {
        /// Have one for this surface, or none where MetalFX refuses.
        pub(in crate::runtime) fn ready(
            between: &mut Option<Self>,
            (site, queue): (&DeviceSite, &wgpu::Queue),
            surface: Option<&SurfaceOutput<'_>>,
        ) {
            if let Some(surface) = surface
                && between
                    .as_ref()
                    .is_none_or(|between| between.extent != surface.extent)
            {
                *between = Self::new(site, queue, surface.extent);
            }
        }

        fn new(site: &DeviceSite, queue: &wgpu::Queue, extent: [u32; 2]) -> Option<Self> {
            let device: &wgpu::Device = site;
            let none = wgpu::TextureUsages::empty();
            let small = extent.map(|side| (side * SMALLER[0]).div_ceil(SMALLER[1]));
            let drawn = [
                Image::new(device, "drawn picture", extent, COLOUR, none)?,
                Image::new(device, "drawn picture", extent, COLOUR, none)?,
            ];
            let written = wgpu::TextureUsages::STORAGE_BINDING;
            let made_up = Image::new(device, "made-up picture", extent, COLOUR, written)?;
            let depth = Image::new(device, "made-up picture depth", small, DEPTH, none)?;
            let motion = Image::new(device, "made-up picture motion", small, MOTION, none)?;
            let interpolator = Interpolator::prepare(
                device,
                [&drawn[0].raw, &made_up.raw, &depth.raw, &motion.raw],
            )?;
            // What MetalFX writes is unknown to wgpu, which would clear the picture as it is first read.
            let mut encoder =
                device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
            clear(&mut encoder, &made_up.view);
            queue.submit([encoder.finish()]);

            let shader = crate::shaders::Shader::Between.compile(site, "made-up pictures");
            let fragment = wgpu::ShaderStages::FRAGMENT;
            let float = wgpu::TextureSampleType::Float { filterable: false };
            let flat = wgpu::TextureViewDimension::D2;
            let reduce_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("made-up picture inputs"),
                entries: &[
                    binding::texture(0, fragment, wgpu::TextureSampleType::Depth, flat),
                    binding::texture(1, fragment, float, flat),
                    binding::uniform(2, fragment, 16),
                ],
            });
            let copy_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("shown picture"),
                entries: &[binding::texture(0, fragment, float, flat)],
            });
            let pipeline = |label, layout, entry, targets: &[Option<wgpu::ColorTargetState>]| {
                let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                    label: Some(label),
                    bind_group_layouts: &[Some(layout)],
                    immediate_size: 0,
                });
                site.render(&wgpu::RenderPipelineDescriptor {
                    label: Some(label),
                    layout: Some(&layout),
                    vertex: wgpu::VertexState {
                        module: &shader,
                        entry_point: Some("vertex"),
                        compilation_options: wgpu::PipelineCompilationOptions::default(),
                        buffers: &[],
                    },
                    primitive: wgpu::PrimitiveState::default(),
                    depth_stencil: None,
                    multisample: wgpu::MultisampleState::default(),
                    fragment: Some(wgpu::FragmentState {
                        module: &shader,
                        entry_point: Some(entry),
                        compilation_options: wgpu::PipelineCompilationOptions::default(),
                        targets,
                    }),
                    multiview_mask: None,
                    cache: None,
                })
            };
            let reduce = pipeline(
                "made-up picture inputs",
                &reduce_layout,
                "reduce",
                &[Some(DEPTH.into()), Some(MOTION.into())],
            );
            let copy = pipeline(
                "shown picture",
                &copy_layout,
                "copy",
                &[Some(COLOUR.into())],
            );
            let copy_groups = [&drawn[0], &drawn[1], &made_up].map(|image| {
                device.create_bind_group(&wgpu::BindGroupDescriptor {
                    label: Some("shown picture"),
                    layout: &copy_layout,
                    entries: &[wgpu::BindGroupEntry {
                        binding: 0,
                        resource: wgpu::BindingResource::TextureView(&image.view),
                    }],
                })
            });
            Some(Self {
                extent,
                interpolator,
                drawn,
                made_up,
                depth,
                motion,
                next: 0,
                last: None,
                waits: false,
                work: VecDeque::new(),
                took: Duration::ZERO,
                reduce,
                reduce_layout,
                reduce_groups: Vec::new(),
                size: device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some("made-up picture size"),
                    size: 16,
                    usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                    mapped_at_creation: false,
                }),
                copy,
                copy_groups,
            })
        }

        /// How long the chip takes to make a picture up.
        pub(in crate::runtime) fn took(&self) -> Duration {
            self.took
        }

        /// Count what it holds. MetalFX does not say what it keeps for itself.
        pub(in crate::runtime) fn tally(&self, tally: &mut MemoryTally) {
            let [one, other] = &self.drawn;
            for image in [one, other, &self.made_up, &self.depth, &self.motion] {
                tally.texture("made-up pictures", image.view.texture());
            }
        }

        /// Where this frame draws its picture, in place of the drawable.
        pub(in crate::runtime) fn canvas(&self) -> SurfaceOutput<'_> {
            SurfaceOutput {
                view: &self.drawn[self.next].view,
                extent: self.extent,
            }
        }

        /// After this frame's picture was drawn, put on the surface what lay between it and the last one, or
        /// the picture itself where the last one is no guide to it. Says which.
        pub(in crate::runtime) fn encode(
            &mut self,
            (device, queue): (&wgpu::Device, &wgpu::Queue),
            (encoder, segments): (&mut wgpu::CommandEncoder, &mut Vec<wgpu::CommandBuffer>),
            (picture, epoch): (Drawn<'_>, u64),
            surface: &SurfaceOutput<'_>,
            interface: Option<&PreparedInterface>,
        ) -> bool {
            while let Some(done) = self.work.front().map(|work| work.completed(true)) {
                match done {
                    Ok(None) if self.work.len() <= crate::runtime::IN_FLIGHT => break,
                    Ok(Some([start, end])) => {
                        // The governor takes any change of this for another display.
                        let took = Duration::try_from_secs_f64(end - start).unwrap_or_default();
                        if took.abs_diff(self.took) > Duration::from_micros(500) {
                            self.took = took;
                        }
                    }
                    Ok(None) | Err(()) => {}
                }
                self.work.pop_front();
            }
            let now = self.next;
            self.next = 1 - now;
            let follows = self.last == Some(epoch) && !picture.reset && picture.camera.is_some();
            self.last = Some(epoch);
            let group = self.inputs(device, picture.depth, picture.motion);
            let [width, height] = picture.extent.map(|side| side as f32);
            queue.write_buffer(
                &self.size,
                0,
                bytemuck::cast_slice(&[width, height, 0.0, 0.0]),
            );
            let attachment = |view| Some(cleared(view));
            {
                let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("made-up picture inputs"),
                    color_attachments: &[
                        attachment(&self.depth.view),
                        attachment(&self.motion.view),
                    ],
                    ..Default::default()
                });
                pass.set_pipeline(&self.reduce);
                pass.set_bind_group(0, &self.reduce_groups[group].1, &[]);
                pass.draw(0..3, 0..1);
            }
            let label = "MetalFX made-up picture";
            let recorded = record_after(device, (encoder, segments), label, |buffer| {
                self.interpolator.encode(
                    buffer,
                    &Picture {
                        now: &self.drawn[now].raw,
                        before: &self.drawn[1 - now].raw,
                        depth: &self.depth.raw,
                        motion: &self.motion.raw,
                        output: &self.made_up.raw,
                        seconds: picture.seconds.max(1e-3),
                        camera: picture.camera.unwrap_or([0.1, 60.0, 1.0]),
                        reset: !follows,
                    },
                );
            });
            let made_up = follows && recorded.is_some();
            self.work.extend(recorded);
            self.waits = made_up;
            let shown = if made_up { 2 } else { now };
            self.show(encoder, surface, shown, interface);
            made_up
        }

        /// Which of the bound inputs are these.
        fn inputs(
            &mut self,
            device: &wgpu::Device,
            depth: &wgpu::TextureView,
            motion: &wgpu::TextureView,
        ) -> usize {
            if let Some(at) = (self.reduce_groups.iter()).position(|(bound, _)| bound == motion) {
                return at;
            }
            // A target that was replaced is let go.
            if self.reduce_groups.len() >= crate::runtime::IN_FLIGHT {
                self.reduce_groups.remove(0);
            }
            let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("made-up picture inputs"),
                layout: &self.reduce_layout,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: wgpu::BindingResource::TextureView(depth),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::TextureView(motion),
                    },
                    wgpu::BindGroupEntry {
                        binding: 2,
                        resource: self.size.as_entire_binding(),
                    },
                ],
            });
            self.reduce_groups.push((motion.clone(), group));
            self.reduce_groups.len() - 1
        }

        /// Put the picture that waits on the surface, if one does.
        pub(in crate::runtime) fn show_drawn(
            &mut self,
            encoder: &mut wgpu::CommandEncoder,
            surface: &SurfaceOutput<'_>,
            interface: Option<&PreparedInterface>,
        ) -> bool {
            if !std::mem::take(&mut self.waits) || surface.extent != self.extent {
                return false;
            }
            self.show(encoder, surface, 1 - self.next, interface);
            true
        }

        fn show(
            &self,
            encoder: &mut wgpu::CommandEncoder,
            surface: &SurfaceOutput<'_>,
            picture: usize,
            interface: Option<&PreparedInterface>,
        ) {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("shown picture"),
                color_attachments: &[Some(cleared(surface.view))],
                ..Default::default()
            });
            pass.set_pipeline(&self.copy);
            pass.set_bind_group(0, &self.copy_groups[picture], &[]);
            pass.draw(0..3, 0..1);
            if let Some(interface) = interface {
                interface.draw_float(&mut pass, surface.extent);
            }
        }
    }

    fn cleared(view: &wgpu::TextureView) -> wgpu::RenderPassColorAttachment<'_> {
        wgpu::RenderPassColorAttachment {
            view,
            depth_slice: None,
            resolve_target: None,
            ops: wgpu::Operations {
                load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                store: wgpu::StoreOp::Store,
            },
        }
    }

    fn clear(encoder: &mut wgpu::CommandEncoder, view: &wgpu::TextureView) {
        encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("made-up picture"),
            color_attachments: &[Some(cleared(view))],
            ..Default::default()
        });
    }
}
