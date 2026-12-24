//! Prepared inputs shared by late scene effects. No allocation occurs in a frame.

use crate::binding;

/// Work recorded after opaque, sky and stars.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AfterOpaqueKind {
    /// Load scene colour, motion and reactive targets and draw into them.
    Render,
    /// A render pass with the forward light group at group 1, for what is lit as the scene is. With
    /// `depth` it draws over the finished picture, with the pass's own inputs at group 2 and the
    /// functions of [`SceneSurface::late_light_source`](super::SceneSurface::late_light_source).
    /// With `write_depth` it draws opaque materials for a stage-boundary cost diagnostic.
    LitRender,
    /// Read requested scene inputs and write declared effect-local resources.
    Compute,
    /// Draw a diagnostic into the resolved linear colour before tone mapping.
    PreTone,
}

/// View-sized, transient images shared within one contribution's late passes.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum AfterOpaqueImages {
    /// No private images.
    #[default]
    None,
    /// A compute pass sampling live scene colour at group 1, binding 2.
    /// Its write-only images begin at binding 3, in format order.
    Capture(&'static [wgpu::TextureFormat]),
    /// Sample the images of an earlier capture, at group 1 starting at binding 3.
    Sample {
        /// The earlier pass's index in this contribution's after-opaque list.
        producer: usize,
        /// Number of images to bind.
        count: u32,
    },
}

impl AfterOpaqueImages {
    pub(crate) const FIRST_IMAGE: u32 = 3;
}

/// One pass after opaque, sky and stars. Scene passes run before reconstruction;
/// pre-tone diagnostics run afterward. List order applies within each stage.
#[derive(Clone, Debug, PartialEq)]
pub struct AfterOpaquePass {
    /// Executor timing name, unique within the effect.
    pub name: String,
    /// Render composition or compute into effect-owned outputs.
    pub kind: AfterOpaqueKind,
    /// Runtime scheduling class. A skipped render pass preserves its loaded attachments.
    pub cadence: super::EffectCadence,
    /// Effect-local resource hazards, including history previous/next/result bindings.
    pub accesses: Vec<super::EffectAccess>,
    /// Sample the current frame's reverse-Z depth at binding 0 of the pass's inputs.
    pub depth: bool,
    /// Attach and store scene depth for a displaced surface. Cannot also sample it.
    pub write_depth: bool,
    /// Sample one shared pre-effect scene-colour copy at group 1, binding 1.
    pub refraction: bool,
    /// Optional private capture or its sampled outputs.
    pub images: AfterOpaqueImages,
}

impl AfterOpaquePass {
    pub(super) fn skippable_composite(&self) -> bool {
        use crate::graph::AccessKind;

        matches!(
            self.kind,
            AfterOpaqueKind::Render | AfterOpaqueKind::LitRender
        ) && self.cadence == super::EffectCadence::Skippable
            && !self.write_depth
            && self.accesses.iter().all(|access| {
                !matches!(
                    access.kind,
                    AccessKind::StorageWrite | AccessKind::StorageReadWrite
                )
            })
    }

    /// Explicit layout of this pass's inputs, at group 1, or at 2 in a
    /// [`AfterOpaqueKind::LitRender`] pass. Group 0 is the scene view layout.
    /// Create the pipeline in `rebuild`; the renderer prepares matching target bindings.
    #[must_use]
    pub fn input_layout(&self, device: &wgpu::Device) -> wgpu::BindGroupLayout {
        device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some(&self.name),
            entries: &self.input_entries(),
        })
    }

    /// The entries of [`Self::input_layout`].
    #[must_use]
    pub fn input_entries(&self) -> Vec<wgpu::BindGroupLayoutEntry> {
        let mut entries = Vec::new();
        for (enabled, binding, sample_type) in [
            (self.depth, 0, wgpu::TextureSampleType::Depth),
            (
                self.refraction,
                1,
                wgpu::TextureSampleType::Float { filterable: false },
            ),
        ] {
            if enabled {
                entries.push(binding::texture(
                    binding,
                    wgpu::ShaderStages::FRAGMENT | wgpu::ShaderStages::COMPUTE,
                    sample_type,
                    wgpu::TextureViewDimension::D2,
                ));
            }
        }
        let sampled = |index| {
            binding::texture(
                index,
                wgpu::ShaderStages::FRAGMENT | wgpu::ShaderStages::COMPUTE,
                wgpu::TextureSampleType::Float { filterable: false },
                wgpu::TextureViewDimension::D2,
            )
        };
        match self.images {
            AfterOpaqueImages::None => {}
            AfterOpaqueImages::Capture(formats) => {
                entries.push(sampled(2));
                entries.extend((AfterOpaqueImages::FIRST_IMAGE..).zip(formats).map(
                    |(index, &format)| {
                        binding::storage_texture(
                            index,
                            wgpu::ShaderStages::COMPUTE,
                            wgpu::StorageTextureAccess::WriteOnly,
                            format,
                            wgpu::TextureViewDimension::D2,
                        )
                    },
                ));
            }
            AfterOpaqueImages::Sample { count, .. } => {
                entries.extend(
                    (AfterOpaqueImages::FIRST_IMAGE..)
                        .take(count as usize)
                        .map(sampled),
                );
            }
        }
        entries
    }
}
