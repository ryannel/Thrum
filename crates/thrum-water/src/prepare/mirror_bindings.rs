use thrum_render::{contribution::SecondaryResizeJob, runtime::DeviceSite};

use super::Prepared;
use crate::optics::mirror::{FIRST_BINDING, Mirrors};

#[derive(Clone)]
pub(super) struct MirrorBindings {
    device: DeviceSite,
    layout: wgpu::BindGroupLayout,
    field: Vec<(u32, Binding)>,
}

#[derive(Clone)]
enum Binding {
    Buffer(wgpu::Buffer, u64, Option<wgpu::BufferSize>),
    Texture(wgpu::TextureView),
    Sampler(wgpu::Sampler),
}

impl Binding {
    fn new(resource: &wgpu::BindingResource<'_>) -> Self {
        match resource {
            wgpu::BindingResource::Buffer(buffer) => {
                Self::Buffer(buffer.buffer.clone(), buffer.offset, buffer.size)
            }
            wgpu::BindingResource::TextureView(view) => Self::Texture((*view).clone()),
            wgpu::BindingResource::Sampler(sampler) => Self::Sampler((*sampler).clone()),
            _ => unreachable!("water field uses single buffers, texture views and samplers"),
        }
    }

    fn resource(&self) -> wgpu::BindingResource<'_> {
        match self {
            Self::Buffer(buffer, offset, size) => {
                wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                    buffer,
                    offset: *offset,
                    size: *size,
                })
            }
            Self::Texture(view) => wgpu::BindingResource::TextureView(view),
            Self::Sampler(sampler) => wgpu::BindingResource::Sampler(sampler),
        }
    }
}

impl MirrorBindings {
    pub(super) fn new(
        device: &DeviceSite,
        layout: &wgpu::BindGroupLayout,
        entries: &[wgpu::BindGroupEntry<'_>],
    ) -> Self {
        Self {
            device: device.clone(),
            layout: layout.clone(),
            field: entries
                .iter()
                .filter(|entry| entry.binding < FIRST_BINDING)
                .map(|entry| (entry.binding, Binding::new(&entry.resource)))
                .collect(),
        }
    }

    fn bind(&self, mirrors: &Mirrors) -> wgpu::BindGroup {
        let entries = self
            .field
            .iter()
            .map(|(binding, resource)| wgpu::BindGroupEntry {
                binding: *binding,
                resource: resource.resource(),
            })
            .chain(mirrors.entries())
            .collect::<Vec<_>>();
        self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("water field"),
            layout: &self.layout,
            entries: &entries,
        })
    }
}

impl Prepared {
    pub(crate) fn mirror_resize_job(&self) -> Option<SecondaryResizeJob> {
        use thrum_render::contribution::SecondaryResize;
        let (Some(mirrors), Some(bindings), Some(index)) =
            (&self.mirrors, &self.mirror_bindings, self.mirror_index())
        else {
            return None;
        };
        let mut graph = self.graph();
        let bindings = bindings.clone();
        let film_bindings = self.film_mirror_bindings.clone();
        let prepare = mirrors.resize();
        Some(Box::new(move |slots| {
            let mirrors = prepare(slots)?;
            mirrors.resize_graph(&mut graph, index);
            let group = bindings.bind(&mirrors);
            let film_group = film_bindings
                .as_ref()
                .map(|bindings| bindings.bind(&mirrors));
            Ok(SecondaryResize::new(
                graph,
                move |water: &mut crate::Water| {
                    let prepared = water.prepared.as_mut().expect("prepared water");
                    prepared.group = group;
                    prepared.film_group = film_group;
                    prepared.mirrors = Some(mirrors);
                    if let Some(pattern) = &mut prepared.pattern {
                        pattern.bound = None;
                    }
                },
            ))
        }))
    }
}
