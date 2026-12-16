//! Fragment observer for isolated replays. The timing draw does not bind
//! a counter or a coverage image. Count invoked, owned work before late
//! depth rejection. Multiple triangles can visit the same display sample.
use std::sync::{Arc, Mutex};
use thrum_render::{
    binding,
    contribution::{EffectAccess, EffectGraph, SceneSurface},
    graph::{AccessKind, ResourceDescriptor, ResourceScope},
};

pub(crate) const BINDING: u32 = 46;
const SHARDS: usize = 64;
const LANES: [&str; 26] = [
    "trial_0",
    "trial_1",
    "trial_2",
    "trial_3",
    "trial_4",
    "trial_5",
    "trial_6",
    "trial_7",
    "trial_8",
    "trial_9",
    "trial_10",
    "trial_11",
    "trial_12",
    "bypass",
    "residual",
    "chop_residual",
    "bracket",
    "lost_owner",
    "height_cap",
    "trial_cap",
    "resample",
    "reuse",
    "transformed",
    "eligible",
    "chop",
    "crossing",
];

/// Handle for an opt-in diagnostic surface replay. Read after submission
/// and before the next upload. The buffer belongs to that device generation.
#[derive(Clone, Default)]
pub struct RiverWorkTap(pub(crate) Arc<Mutex<Option<wgpu::Buffer>>>);

impl RiverWorkTap {
    /// The submitted counter buffer, ready for a copy by the observer.
    /// # Panics
    /// If another thread poisoned the handle.
    #[must_use]
    pub fn submitted(&self) -> Option<wgpu::Buffer> {
        self.0.lock().expect("river work").clone()
    }

    /// Reduce the counters and return the row-major bit mask of touched
    /// samples. Its stride is the active width, with no padding between rows.
    /// # Errors
    /// Rejects a wrong buffer length or extent.
    pub fn reduce(
        words: &[u32],
        extent: [u32; 2],
    ) -> Result<(std::collections::BTreeMap<&'static str, u64>, &[u32]), &'static str> {
        let pixels = u64::from(extent[0]) * u64::from(extent[1]);
        let header = LANES.len() * SHARDS;
        if pixels == 0 || (words.len() as u64) < header as u64 + pixels.div_ceil(32) {
            return Err("truncated river witness");
        }
        let (bins, tail) = words.split_at(header);
        let counts = LANES
            .into_iter()
            .zip(
                bins.as_chunks::<SHARDS>()
                    .0
                    .iter()
                    .map(|shard| shard.iter().copied().map(u64::from).sum()),
            )
            .collect();
        let mask =
            &tail[..usize::try_from(pixels.div_ceil(32)).map_err(|_| "river witness too large")?];
        Ok((counts, mask))
    }
}

pub(crate) fn make(surface: &SceneSurface<'_>) -> Result<wgpu::Buffer, String> {
    let [x, y] = surface
        .render_capacity
        .ok_or("river work requires a frame host")?;
    let pixels = u64::from(x) * u64::from(y);
    let bytes = 4 * (pixels.div_ceil(32) + (LANES.len() * SHARDS) as u64);
    if pixels == 0
        || pixels > u64::from(u32::MAX)
        || bytes > surface.limits.max_storage_buffer_binding_size
    {
        return Err("river work exceeds the device's diagnostic buffer budget".into());
    }
    Ok(surface.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("river work"),
        size: bytes,
        usage: wgpu::BufferUsages::STORAGE
            | wgpu::BufferUsages::COPY_SRC
            | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    }))
}

pub(crate) fn layout(buffer: &wgpu::Buffer) -> wgpu::BindGroupLayoutEntry {
    binding::storage(BINDING, wgpu::ShaderStages::FRAGMENT, false, buffer.size())
}
pub(crate) fn entry(buffer: &wgpu::Buffer) -> wgpu::BindGroupEntry<'_> {
    wgpu::BindGroupEntry {
        binding: BINDING,
        resource: buffer.as_entire_binding(),
    }
}

pub(crate) fn declare(buffer: &wgpu::Buffer, graph: &mut EffectGraph) -> EffectAccess {
    let resource = graph.resources.len();
    graph.resources.push((
        ResourceDescriptor::Buffer {
            bytes: buffer.size(),
            usage: buffer.usage(),
        },
        ResourceScope::Persistent {
            owner: 0x7269_7677,
            epoch: 0,
            initialized: true,
        },
    ));
    EffectAccess {
        resource,
        range: 0..buffer.size(),
        kind: AccessKind::StorageWrite,
        view: None,
        history: None,
    }
}

pub(crate) fn source(suffix: &mut String, flow: bool, measure: bool) {
    use std::fmt::Write;
    suffix.push_str("struct RiverTrial { steps:u32, probes:u32, reused:u32, reason:u32, play:bool, chop:bool, crossing:bool, }\n");
    if measure {
        writeln!(suffix,"@group(3) @binding({BINDING}) var<storage, read_write> river_work: array<atomic<u32>>;\nconst RIVER_SHARDS={SHARDS}u;\nconst RIVER_MASK={}u;",SHARDS*LANES.len()).expect("write observer header");
        suffix.push_str(include_str!("river_work.wgsl"));
    } else {
        suffix.push_str("fn river_visit(_p:vec2<u32>,_work:RiverTrial,_transformed:bool) {}\n");
    }
    if flow {
        suffix.push_str(include_str!("map_gpu/flow_depth_guard.wgsl"));
    }
    suffix.push_str(include_str!("map_gpu/river_depth_refine.wgsl"));
    suffix.push_str(if flow {
        include_str!("map_gpu/flow_depth_steps.wgsl")
    } else {
        include_str!("map_gpu/river_depth_steps.wgsl")
    });
    suffix.push_str(include_str!("map_gpu/river_depth_iteration.wgsl"));
    suffix.push_str(if flow {
        include_str!("map_gpu/flow_depth_exit.wgsl")
    } else {
        include_str!("map_gpu/river_depth_exit.wgsl")
    });
    suffix.push_str(include_str!("map_gpu/river_depth_bracket.wgsl"));
}

#[cfg(test)]
mod tests;
