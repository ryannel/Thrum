//! The scene-layout group a cooked draw leaves at index 2.
//!
//! Rigid, volume, foliage and impostor draws bind material groups wider than the scene's
//! material layout, and a contribution list rebinds nothing between its entries. So after
//! its last draw in a main forward, ambient-receiver or secondary view pass, cooked draw
//! binds one group of that pass's scene material layout, made here when the generation's
//! pipelines are prepared. Its contents need only be valid for the layout: no later entry
//! that inherits it reads them.

use thrum_render::contribution::SceneSurface;

pub(super) struct SceneGroups {
    main: wgpu::BindGroup,
    views: Vec<wgpu::BindGroup>,
}

impl SceneGroups {
    pub(super) fn new(
        surface: &SceneSurface<'_>,
        defaults: &[wgpu::TextureView; 3],
        sampler: &wgpu::Sampler,
    ) -> Self {
        let device = surface.device;
        let material = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("cooked scene material"),
            size: thrum_render::abi::MATERIAL_BYTES as u64,
            usage: wgpu::BufferUsages::STORAGE,
            mapped_at_creation: false,
        });
        let [normal, white, detail] = defaults;
        let group = |layout: &wgpu::BindGroupLayout| {
            let view = wgpu::BindingResource::TextureView;
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("cooked scene material"),
                layout,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: material.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: view(white),
                    },
                    wgpu::BindGroupEntry {
                        binding: 2,
                        resource: view(normal),
                    },
                    wgpu::BindGroupEntry {
                        binding: 3,
                        resource: view(white),
                    },
                    wgpu::BindGroupEntry {
                        binding: 4,
                        resource: view(detail),
                    },
                    wgpu::BindGroupEntry {
                        binding: 5,
                        resource: wgpu::BindingResource::Sampler(sampler),
                    },
                ],
            })
        };
        Self {
            main: group(surface.material_layout),
            views: surface
                .secondary_surfaces
                .iter()
                .map(|view| group(view.material_layout))
                .collect(),
        }
    }

    /// The group for the main forward and ambient-receiver passes.
    pub(super) fn main(&self) -> &wgpu::BindGroup {
        &self.main
    }

    /// The group for secondary view `index`, whose layout that view prepared.
    pub(super) fn view(&self, index: usize) -> Option<&wgpu::BindGroup> {
        self.views.get(index)
    }
}
