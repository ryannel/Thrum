//! Detached capacity preparation. Snapshot only immutable bindings and
//! replacement recipes. The live contribution can still advance before
//! publication, including while a candidate is discarded.
use thrum_render::{
    contribution::{EffectGraph, ExtentResizeJob, SecondaryResize, SecondaryResizeJob},
    graph::{AccessKind, ResourceDescriptor},
    runtime::DeviceSite,
};

use super::Prepared;

#[derive(Clone)]
pub(super) struct Bindings {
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

impl Bindings {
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
                .map(|entry| (entry.binding, Binding::new(&entry.resource)))
                .collect(),
        }
    }

    fn replace<'a>(&mut self, replacements: impl IntoIterator<Item = wgpu::BindGroupEntry<'a>>) {
        for entry in replacements {
            let resource = self
                .field
                .iter_mut()
                .find(|(slot, _)| *slot == entry.binding)
                .expect("same water layout");
            resource.1 = Binding::new(&entry.resource);
        }
    }

    fn bind(&self, label: &str) -> wgpu::BindGroup {
        let entries = self
            .field
            .iter()
            .map(|(binding, resource)| wgpu::BindGroupEntry {
                binding: *binding,
                resource: resource.resource(),
            })
            .collect::<Vec<_>>();
        self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some(label),
            layout: &self.layout,
            entries: &entries,
        })
    }
}

// Both the coverage and overlay late passes own one storage write.
// Keep resource identity and all readers, replacing only its dimensions.
fn target(graph: &mut EffectGraph, index: usize, descriptor: ResourceDescriptor) {
    let output = graph.after_opaque[index]
        .accesses
        .iter()
        .find(|a| a.kind == AccessKind::StorageWrite)
        .expect("water image writer");
    graph.resources[output.resource].0 = descriptor;
}

impl Prepared {
    pub(crate) fn mirror_resize_job(&self) -> Option<SecondaryResizeJob> {
        let job = self.resize_job(None, true)?;
        Some(Box::new(move |slots| job(Some(slots))))
    }

    pub(crate) fn resize_job(
        &self,
        extent: Option<[u32; 2]>,
        secondary: bool,
    ) -> Option<ExtentResizeJob> {
        let mirrors = self
            .mirrors
            .as_ref()
            .filter(|_| secondary)
            .map(|m| (self.mirror_index().expect("mirror pass"), m.resize()));
        let lens = self
            .lens_history
            .as_ref()
            .zip(extent)
            .filter(|(h, e)| h.needs_capacity(*e))
            .map(|(h, e)| {
                (
                    self.lens_resolve_index().expect("resolve"),
                    h.resize(e),
                    self.lens_cut.as_ref().expect("cut").resize_writer(),
                )
            });
        let overlay = self
            .overlay_depth
            .as_ref()
            .zip(extent)
            .filter(|(d, e)| d.needs_capacity(*e))
            .map(|(d, e)| {
                (
                    self.overlay_depth_index().expect("overlay pass"),
                    d.resize(e),
                )
            });
        if mirrors.is_none() && lens.is_none() && overlay.is_none() {
            return None;
        }
        let mut graph = self.graph();
        // These attachments have fixed world resolution. A replacement
        // graph must still lend every rung and the column pass their views.
        let targets: Vec<_> = (0..graph.passes.len())
            .filter_map(|index| {
                self.caustics
                    .as_ref()?
                    .target(index)
                    .cloned()
                    .map(|view| (index, view))
            })
            .collect();
        let mut surface = self.surface_bindings.clone();
        let mut film = self.film_mirror_bindings.clone();
        let mut layer = self.overlay_bindings.clone();
        Some(Box::new(move |slots| {
            let mirrors = if let Some((index, prepare)) = mirrors {
                let m = prepare(slots.expect("replacement mirrors"))?;
                m.resize_graph(&mut graph, index);
                surface
                    .as_mut()
                    .expect("mirror surface")
                    .replace(m.entries());
                if let Some(fields) = &mut film {
                    fields.replace(m.entries());
                }
                Some(m)
            } else {
                None
            };
            let lens = lens.map(|(index, prepare, bind)| {
                let fields = surface.as_mut().expect("lens fields");
                let history = prepare(&fields.device);
                target(&mut graph, index, history.descriptor());
                fields.replace(history.entries());
                let writer = bind(&fields.device, &history);
                (history, writer)
            });
            let overlay = overlay.map(|(index, prepare)| {
                let fields = layer.as_mut().expect("overlay fields");
                let depth = prepare(&fields.device);
                target(&mut graph, index, depth.descriptor());
                fields.replace([depth.entry()]);
                let group = fields.bind("water overlay inputs");
                (depth, group)
            });
            let group = (mirrors.is_some() || lens.is_some())
                .then(|| surface.as_ref().expect("fields").bind("water field"));
            let film_group = mirrors
                .as_ref()
                .and(film.as_ref())
                .map(|b| b.bind("standing film field"));
            Ok(
                SecondaryResize::new(graph, move |water: &mut crate::Water| {
                    let p = water.prepared.as_mut().expect("prepared water");
                    if let Some(group) = group {
                        p.surface_bindings = surface;
                        p.group = group;
                        if let Some(pattern) = &mut p.pattern {
                            pattern.bound = None;
                        }
                    }
                    if let Some(mirrors) = mirrors {
                        p.mirrors = Some(mirrors);
                        p.film_group = film_group;
                        p.film_mirror_bindings = film;
                    }
                    if let Some((history, writer)) = lens {
                        p.lens_history = Some(history);
                        p.lens_cut.as_mut().expect("cut").install_writer(writer);
                    }
                    if let Some((depth, group)) = overlay {
                        p.overlay_depth = Some(depth);
                        p.overlay_inputs = Some(group);
                        p.overlay_bindings = layer;
                    }
                    let bytes = water.resource_bytes();
                    water.report.lock().expect("water report").resources = bytes;
                })
                .with_effect_draw_targets(targets),
            )
        }))
    }
}
