//! Detached preparation of the textures and bindings sized by the render extent.

use super::{
    HISTORY_TEXTURE_OWNER, Layer, TRACE_TEXTURE_OWNER, prepare, temporal,
    trace_group::{TraceBindings, TraceGroups},
};
use thrum_render::{
    contribution::EffectGraph,
    graph::{ResourceDescriptor, ResourceScope},
};

pub(super) struct Bindings {
    pub(super) trace: TraceBindings,
    pub(super) compose_layout: wgpu::BindGroupLayout,
}

pub(crate) struct Inputs {
    trace: TraceBindings,
    compose_layout: wgpu::BindGroupLayout,
    resolve_layout: wgpu::BindGroupLayout,
    params: wgpu::Buffer,
    exposure: [wgpu::Buffer; 2],
    extent: [u32; 2],
    per_pixel_stops: bool,
}

pub(crate) struct Targets {
    fresh: [wgpu::Texture; 2],
    trace: TraceGroups,
    compose: wgpu::BindGroup,
    resolve: temporal::Targets,
}

impl Layer {
    pub(crate) fn resize_inputs(&self, extent: [u32; 2]) -> Inputs {
        let size = self.textures[0].size();
        Inputs {
            trace: self.resize_bindings.trace.clone(),
            compose_layout: self.resize_bindings.compose_layout.clone(),
            resolve_layout: self.temporal.layout.clone(),
            params: self.params.clone(),
            exposure: self.temporal.exposure.clone(),
            per_pixel_stops: self.stops.per_pixel(),
            extent: [
                extent[0].max(2 * size.width),
                extent[1].max(2 * size.height),
            ],
        }
    }
}

impl Inputs {
    pub(crate) fn prepare(self, device: &wgpu::Device) -> Targets {
        let fresh = prepare::transport_textures(device, self.extent, self.per_pixel_stops);
        let compose = temporal::compose_group(device, &self.params, &fresh, &self.compose_layout);
        let resolve = temporal::Targets::new(
            device,
            &self.params,
            &fresh,
            &self.compose_layout,
            &self.resolve_layout,
            &self.exposure,
            None,
            self.per_pixel_stops,
        );
        let trace = self.trace.bind(device, &fresh, &resolve);
        Targets {
            fresh,
            trace,
            compose,
            resolve,
        }
    }
}

impl Targets {
    pub(crate) fn update_graph(&self, graph: &mut EffectGraph) {
        // The bindings and subresource accesses are unchanged. Only the
        // descriptors for the trace outputs and the two history pairs grow.
        for (descriptor, scope) in &mut graph.resources {
            let (owner, first, textures) = match *scope {
                ResourceScope::Persistent { owner, .. } => {
                    (owner, TRACE_TEXTURE_OWNER, &self.fresh)
                }
                ResourceScope::History { owner, .. } => {
                    (owner, HISTORY_TEXTURE_OWNER, &self.resolve.textures[0])
                }
                _ => continue,
            };
            for (index, texture) in textures.iter().enumerate() {
                if owner == first + index as u64 {
                    *descriptor = ResourceDescriptor::of_texture(texture);
                }
            }
        }
    }

    pub(crate) fn resource_bytes(&self) -> Vec<(String, u64)> {
        super::target_bytes(&self.fresh, &self.resolve.textures)
    }

    pub(crate) fn install(self, layer: &mut Layer) {
        layer.textures = self.fresh;
        layer.trace_groups = self.trace;
        layer.compose_group = self.compose;
        layer.temporal.targets = self.resolve;
        layer.invalidate();
    }
}
