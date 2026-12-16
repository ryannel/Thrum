//! Tick state that a re-preparation of presentation keeps, as for a change of quality.

use super::Prepared;
use crate::{
    foam::Foam, interaction::Interaction, map_gpu::MapGpu, query::Readback, records::Parameters,
    surf::SurfGpu,
};
use thrum_render::contribution::SceneSurface;
use thrum_water_model::Map;

/// The map, the wave field, interaction waves, the body query's readback ring and the foam
/// stocks, kept when only presentation is re-prepared.
#[derive(Default)]
pub(crate) struct Carried {
    pub(in crate::prepare) map: Option<MapGpu>,
    pub(in crate::prepare) surf: Option<SurfGpu>,
    pub(in crate::prepare) ambient: Option<thrum_sea::Ambient>,
    pub(in crate::prepare) parameters: Option<wgpu::Buffer>,
    pub(in crate::prepare) interaction: Option<Interaction>,
    pub(in crate::prepare) query: Option<Readback>,
    pub(in crate::prepare) foam: Option<Foam>,
}

impl Carried {
    pub(crate) fn has_query(&self) -> bool {
        self.query.is_some()
    }
}

impl Prepared {
    /// Release presentation and keep the tick's state for the next preparation.
    pub(crate) fn into_carried(self) -> Carried {
        Carried {
            map: self.map,
            surf: self.surf,
            ambient: self.ambient,
            parameters: Some(self.parameters),
            interaction: self.interaction,
            query: self.query,
            foam: self.foam,
        }
    }
}

/// The carried map, or a new one for a mapped water.
pub(super) fn map(
    carried: Option<MapGpu>,
    surface: &SceneSurface<'_>,
    map: Option<&Map>,
) -> Result<Option<MapGpu>, String> {
    match carried {
        Some(map) => Ok(Some(map)),
        None => map
            .map(|map| MapGpu::new(surface.device, surface.queue, map))
            .transpose()
            .map_err(|e| e.to_string()),
    }
}

/// The carried surf field, or a new one when the map has surf and the water draws waves.
pub(super) fn surf(
    carried: Option<SurfGpu>,
    surface: &SceneSurface<'_>,
    map: &Map,
    waves: bool,
) -> Result<Option<SurfGpu>, String> {
    match carried {
        Some(surf) => Ok(Some(surf)),
        None => map
            .surf_profile()
            .filter(|_| waves)
            .map(|profile| SurfGpu::new(surface.device, surface.queue, map, profile))
            .transpose()
            .map_err(|error| error.to_string()),
    }
}

/// The carried parameter buffer, or a new one.
pub(super) fn parameters(carried: Option<wgpu::Buffer>, device: &wgpu::Device) -> wgpu::Buffer {
    carried.unwrap_or_else(|| {
        device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("water parameters"),
            size: size_of::<Parameters>() as u64,
            usage: wgpu::BufferUsages::UNIFORM
                | wgpu::BufferUsages::STORAGE
                | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        })
    })
}
