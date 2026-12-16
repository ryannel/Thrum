//! Device-local material groups for the same publication the row route draws.

use super::{LiveRows, MeshRows};
use crate::synthetic::mesh_arena::MeshId;

pub(in crate::synthetic) enum RowMaterial<'a> {
    Loading,
    Default,
    Bound(&'a wgpu::BindGroup),
}

#[derive(Clone)]
struct Binding {
    view: wgpu::TextureView,
    group: wgpu::BindGroup,
    mean_rgb: Option<[f32; 3]>,
}

pub(in crate::synthetic) struct RowMaterials {
    declared: Vec<bool>,
    table: wgpu::Buffer,
    defaults: Vec<wgpu::TextureView>,
    sampler: wgpu::Sampler,
    committed: Vec<Option<Binding>>,
    pending: Vec<Option<Binding>>,
    serial: Option<u64>,
    switching: bool,
}

impl RowMaterials {
    pub(in crate::synthetic) fn new(
        device: &wgpu::Device,
        reader: &MeshRows,
        table: wgpu::Buffer,
        defaults: Vec<wgpu::TextureView>,
    ) -> Option<Self> {
        let declared = reader.base_colour_rows();
        if !declared.contains(&true) {
            return None;
        }
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("cooked row base colour"),
            address_mode_u: wgpu::AddressMode::Repeat,
            address_mode_v: wgpu::AddressMode::Repeat,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Linear,
            ..Default::default()
        });
        Some(Self {
            declared,
            table,
            defaults,
            sampler,
            committed: Vec::new(),
            pending: Vec::new(),
            serial: None,
            switching: false,
        })
    }

    pub(in crate::synthetic) fn import_count(&self) -> usize {
        self.declared.iter().filter(|bound| **bound).count()
    }

    pub(super) fn record(
        &mut self,
        rows: &LiveRows,
        device: &wgpu::Device,
        layout: &wgpu::BindGroupLayout,
    ) {
        self.switching = rows.switching();
        let Some(state) = rows.reader().state() else {
            return;
        };
        // A visual candidate may have inherited the old bindings before residency
        // retired its set. Only the reader's committed publication can make them
        // drawable. An offered switch below can still draw its pending views.
        if state.identity.is_none() {
            self.committed.clear();
        }
        let publication = state.pending.as_ref().and_then(|p| {
            p.base_colours
                .as_ref()
                .map(|views| (p.serial, views, p.base_colour_means.as_deref()))
        });
        if self.serial == publication.map(|(serial, _, _)| serial) {
            return;
        }
        self.pending.clear();
        self.serial = None;
        if let Some((serial, views, means)) = publication {
            for (index, view) in views.iter().enumerate() {
                let mean_rgb = means.and_then(|list| list.get(index).copied().flatten());
                let binding = view.as_ref().map(|view| {
                    let mut bound = self
                        .committed
                        .iter()
                        .chain(&self.pending)
                        .flatten()
                        .find(|bound| bound.view == *view)
                        .cloned()
                        .unwrap_or_else(|| self.bind(device, layout, view));
                    if mean_rgb.is_some() {
                        bound.mean_rgb = mean_rgb;
                    }
                    bound
                });
                self.pending.push(binding);
            }
            self.serial = Some(serial);
        }
    }

    pub(super) fn inherit(
        &mut self,
        previous: &Self,
        device: &wgpu::Device,
        layout: &wgpu::BindGroupLayout,
    ) {
        // The layout and table belong to this visual preparation, even on the same device.
        self.committed.clear();
        for binding in &previous.committed {
            let rebuilt = binding.as_ref().map(|binding| {
                self.committed
                    .iter()
                    .flatten()
                    .find(|bound| bound.view == binding.view)
                    .cloned()
                    .unwrap_or_else(|| self.bind(device, layout, &binding.view))
            });
            self.committed.push(rebuilt);
        }
    }

    pub(super) fn submitted(&mut self) {
        if self.switching {
            std::mem::swap(&mut self.committed, &mut self.pending);
            // Submitted command buffers retain their bindings through completion.
            self.pending.clear();
            self.serial = None;
            self.switching = false;
        }
    }

    fn bind(
        &self,
        device: &wgpu::Device,
        layout: &wgpu::BindGroupLayout,
        view: &wgpu::TextureView,
    ) -> Binding {
        Binding {
            view: view.clone(),
            group: super::super::material_group(
                device,
                layout,
                &self.table,
                [
                    view,
                    &self.defaults[1],
                    &self.defaults[2],
                    &self.defaults[3],
                ],
                &self.sampler,
            ),
            mean_rgb: None,
        }
    }

    pub(in crate::synthetic) fn base_colour_mean(&self, mesh: MeshId) -> Option<[f32; 3]> {
        let row = mesh.row().checked_sub(2)? as usize;
        if self.declared.get(row) != Some(&true) {
            return None;
        }
        let rows = if self.switching {
            &self.pending
        } else {
            &self.committed
        };
        rows.get(row)?.as_ref()?.mean_rgb
    }

    /// Select the group, or hide a bound row that is not resident on this device.
    pub(in crate::synthetic) fn select(&self, mesh: MeshId) -> RowMaterial<'_> {
        let Some(row) = mesh
            .row()
            .checked_sub(2)
            .map(|row| row as usize)
            .filter(|&row| self.declared.get(row) == Some(&true))
        else {
            return RowMaterial::Default;
        };
        let rows = if self.switching {
            &self.pending
        } else {
            &self.committed
        };
        rows.get(row)
            .and_then(Option::as_ref)
            .map_or(RowMaterial::Loading, |binding| {
                RowMaterial::Bound(&binding.group)
            })
    }
}
