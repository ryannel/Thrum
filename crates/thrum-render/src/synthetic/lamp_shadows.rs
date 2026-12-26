//! Lamp shadows: a small map round each lamp of how far its light gets, made before the forward
//! pass, which reads it.
//!
//! A ray from each pixel to each lamp costs as much as the rest of the picture several times over,
//! because a fragment shader that asks a ray query runs slowly whether or not it asks. A map costs
//! the same rays at any picture size, and its edges are soft. What no ray meets, people and cloth
//! for the most part, is drawn on to the [`faces`] of a cube round the lamps that reach it, and the
//! nearer of the two is kept. A device that traces no rays draws everything there ([`drawn`]).

use bytemuck::Zeroable;
use glam::Vec3;

use super::{RenderError, SyntheticPointLight};
use crate::binding;
use crate::capabilities::LampShadowMethod;
use crate::contribution::{
    LampsReached, QualityInvalidation, QualityKnob, QualitySettings, SceneShadowSurface,
};
use crate::graph::{
    Access, AccessKind, CompiledPass, FrameGraph, GraphDepthAttachment, PassBody, PassScope,
    PipelineKey, ResourceDescriptor, ResourceId, ResourceScope,
};
use crate::light_group as slots;
use crate::pass_key::{PassKey, PipelineRole};
use crate::records::{LampCarriers, LampMapRefresh, LampMaps};
use crate::runtime::{DeviceSite, PipelineInput};

mod drawn;
mod faces;
pub(crate) use drawn::CASTER_BITS;
pub(super) use drawn::Caster;
use faces::Faces;

/// The most lamps with a map. The rest shine through what is in their way.
pub(crate) const MAPS: usize = 32;
/// Texels along a map's side, its gutter included.
const SIDE: u32 = 512;
/// The shader's workgroup side.
const GROUP: u32 = 8;
/// Names the images and buffers the maps keep between pictures.
const FACES_OWNER: u64 = 0x4c4d_0002;
/// How far a lamp may move between two pictures and still be the lamp its map was traced from.
const SAME_LAMP: f32 = 1.0;

/// One map: where it was traced from, and when.
#[derive(Clone, Copy)]
struct Held {
    centre: Vec3,
    reach: f32,
    traced: u64,
}

/// Which lamp has which map, and which maps to trace for this picture.
#[derive(Default)]
struct Plan {
    held: [Option<Held>; MAPS],
    frame: u64,
}

impl Plan {
    /// Give the lamps that matter most from `eye` a map each and choose at most `most` maps to
    /// trace again: the two lamps that matter most, then those that moved, then those whose shadows
    /// would step furthest. A lamp with no map yet is always traced, so none shines through a wall for a
    /// picture first.
    fn update(
        &mut self,
        lights: &[SyntheticPointLight],
        eye: Vec3,
        most: usize,
    ) -> (LampMaps, LampMapRefresh) {
        self.frame += 1;
        let mut maps = LampMaps {
            lamps: [[0.0, 0.0, 0.0, -1.0]; 256],
        };
        let mut lit: Vec<_> = lights
            .iter()
            .enumerate()
            .take(maps.lamps.len())
            .filter(|(_, light)| light.is_lit())
            .collect();
        lit.sort_by(|(_, a), (_, b)| b.matters_from(eye).total_cmp(&a.matters_from(eye)));
        lit.truncate(MAPS);
        let mut claimed = [None; MAPS];
        let mut mapped = Vec::with_capacity(lit.len());
        for (rank, &(index, light)) in lit.iter().enumerate() {
            let at = Vec3::from_array(light.position);
            let nearest = (0..MAPS)
                .filter(|&map| claimed[map].is_none())
                .filter_map(|map| Some((map, self.held[map]?.centre.distance_squared(at))))
                .filter(|&(_, moved)| moved < SAME_LAMP * SAME_LAMP)
                .min_by(|(_, a), (_, b)| a.total_cmp(b));
            if let Some((map, _)) = nearest {
                claimed[map] = Some(index);
            }
            mapped.push((rank, index, light, nearest.map(|(map, _)| map)));
        }
        // The lamps with no map take those that nobody claimed.
        let mut free = (0..MAPS).filter(|&map| claimed[map].is_none());
        for (_, _, _, map) in mapped.iter_mut().filter(|(_, _, _, map)| map.is_none()) {
            *map = free.next().inspect(|&map| self.held[map] = None);
        }
        for map in free {
            self.held[map] = None;
        }
        let mut due: Vec<_> = mapped
            .iter()
            .filter_map(|&(rank, _, light, map)| {
                let map = map?;
                let at = Vec3::from_array(light.position);
                let urgency = match self.held[map] {
                    None => 0,
                    Some(_) if rank < 2 => 1,
                    Some(held) if held.centre != at || held.reach < light.radius => 2,
                    Some(_) => 3,
                };
                // A shadow that waits moves in steps, which look the larger the nearer they are.
                let waited = self.held[map].map_or(0, |held| self.frame - held.traced);
                let step = waited as f32 * light.matters_from(eye).sqrt();
                Some((urgency, step, map, light))
            })
            .collect();
        due.sort_by(|(a, near, ..), (b, far, ..)| a.cmp(b).then(far.total_cmp(near)));
        let new = due.iter().take_while(|(urgency, ..)| *urgency == 0).count();
        due.truncate(most.max(new));
        let mut refresh = LampMapRefresh::zeroed();
        for (row, &(_, _, map, light)) in refresh.maps.iter_mut().zip(&due) {
            self.held[map] = Some(Held {
                centre: Vec3::from_array(light.position),
                reach: light.radius,
                traced: self.frame,
            });
            let [x, y, z] = light.position;
            let [mut first, second, mut third] = light.body_lanes();
            first[3] = f32::from(u8::try_from(map).unwrap_or(0));
            let carrier = light.carried.and_then(|carried| carried.carrier);
            let carrier = carrier.unwrap_or_default();
            third[3] = carrier.height;
            let foot = Vec3::from_array(carrier.foot).extend(carrier.radius);
            *row = [
                [x, y, z, light.radius],
                first,
                second,
                third,
                foot.to_array(),
            ];
        }
        refresh.count[0] = u32::try_from(due.len()).unwrap_or(0);
        for (_, index, _, map) in mapped {
            if let Some((map, held)) = map.and_then(|map| Some((map, self.held[map]?))) {
                let layer = f32::from(u8::try_from(map).unwrap_or(0));
                maps.lamps[index] = held.centre.extend(layer).to_array();
            }
        }
        (maps, refresh)
    }
}

/// The maps, the passes that fill them and what the forward pass reads.
pub(super) struct LampShadows {
    pub(super) settings: QualitySettings,
    plan: Plan,
    /// The maps to fill for this picture.
    due: LampMapRefresh,
    refresh: wgpu::Buffer,
    /// The slots of the scene that are somebody who carries a lamp, or are worn or held by them, in order.
    carried: Vec<u32>,
    source: Source,
}

/// What fills the maps.
enum Source {
    Traced(Box<Traced>),
    Drawn(Box<drawn::Drawn>),
}

struct Traced {
    faces: Faces,
    queue: wgpu::Queue,
    lamps: wgpu::Buffer,
    carriers: wgpu::Buffer,
    distances: wgpu::TextureView,
    sampler: wgpu::Sampler,
    layout: PipelineInput<wgpu::BindGroupLayout>,
    trace: crate::runtime::ComputePipeline,
}

/// A uniform buffer that holds one `T`.
fn uniform<T>(device: &DeviceSite, label: &str) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor {
        label: Some(label),
        size: size_of::<T>() as u64,
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}

impl Traced {
    fn new(device: &DeviceSite, queue: &wgpu::Queue) -> Self {
        let stage = wgpu::ShaderStages::COMPUTE;
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("lamp maps"),
            entries: &[
                binding::acceleration_structure(0, stage),
                binding::uniform(1, stage, size_of::<LampMapRefresh>() as u64),
                binding::storage_texture(
                    2,
                    stage,
                    wgpu::StorageTextureAccess::WriteOnly,
                    wgpu::TextureFormat::R32Float,
                    wgpu::TextureViewDimension::D2Array,
                ),
                binding::texture(
                    3,
                    stage,
                    wgpu::TextureSampleType::Depth,
                    wgpu::TextureViewDimension::D2,
                ),
                binding::uniform(4, stage, size_of::<LampCarriers>() as u64),
            ],
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("lamp maps"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let trace = device.compute(&wgpu::ComputePipelineDescriptor {
            label: Some("lamp maps"),
            layout: Some(&pipeline_layout),
            module: &crate::shaders::Shader::LampMaps.compile(device, "lamp maps"),
            entry_point: Some("trace"),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            cache: None,
        });
        let distances = device
            .create_texture(&wgpu::TextureDescriptor {
                label: Some("lamp maps"),
                size: wgpu::Extent3d {
                    width: SIDE,
                    height: SIDE,
                    depth_or_array_layers: u32::try_from(MAPS).expect("a small count"),
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::R32Float,
                usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::STORAGE_BINDING,
                view_formats: &[],
            })
            .create_view(&wgpu::TextureViewDescriptor {
                dimension: Some(wgpu::TextureViewDimension::D2Array),
                ..Default::default()
            });
        Self {
            faces: Faces::new(device),
            queue: queue.clone(),
            lamps: uniform::<LampMaps>(device, "lamp map places"),
            carriers: uniform::<LampCarriers>(device, "lamp carriers"),
            distances,
            sampler: device.create_sampler(&wgpu::SamplerDescriptor {
                label: Some("lamp maps"),
                ..Default::default()
            }),
            layout,
            trace,
        }
    }
}

impl LampShadows {
    /// `instances` is the layout of the group that holds the casters' rows and meshes.
    pub(super) fn new(
        device: &DeviceSite,
        queue: &wgpu::Queue,
        method: LampShadowMethod,
        instances: &wgpu::BindGroupLayout,
    ) -> Self {
        let settings = QualitySettings::new(vec![QualityKnob {
            name: "lamp maps".into(),
            effect: "Lamp shadow maps made again for each picture",
            value: 4,
            range: 1..=u32::try_from(MAPS).expect("a small count"),
            invalidation: QualityInvalidation::None,
            governor_steps: Some([4, 3, 2]),
        }])
        .expect("valid lamp shadow control");
        let refresh = uniform::<LampMapRefresh>(device, "lamp map refresh");
        let source = match method {
            LampShadowMethod::Traced => Source::Traced(Box::new(Traced::new(device, queue))),
            LampShadowMethod::Drawn => Source::Drawn(Box::new(drawn::Drawn::new(
                device, queue, &refresh, instances,
            ))),
        };
        Self {
            settings,
            plan: Plan::default(),
            due: LampMapRefresh::zeroed(),
            refresh,
            carried: Vec::new(),
            source,
        }
    }

    /// Choose this picture's maps. `carried` are the scene's slots that a lamp may be carried by.
    pub(super) fn update(
        &mut self,
        queue: &wgpu::Queue,
        (lights, carried): (&[SyntheticPointLight], &[u32]),
        eye: Vec3,
    ) {
        self.carried.clear();
        self.carried.extend_from_slice(carried);
        self.carried.sort_unstable();
        let most = self.settings.knobs()[0].value as usize;
        let maps;
        (maps, self.due) = self.plan.update(lights, eye, most);
        // What stands round the lamps is known once the picture is recorded, and with it which maps
        // are made and how.
        let lamps = match &self.source {
            Source::Traced(traced) => &traced.lamps,
            Source::Drawn(drawn) => &drawn.maps,
        };
        queue.write_buffer(lamps, 0, bytemuck::bytes_of(&maps));
    }

    /// What a contribution's pipelines need to draw on the faces round a lamp.
    pub(super) fn faces(&self) -> SceneShadowSurface<'_> {
        self.cube().surface()
    }

    fn cube(&self) -> &Faces {
        match &self.source {
            Source::Traced(traced) => &traced.faces,
            Source::Drawn(drawn) => &drawn.faces,
        }
    }

    /// Whether a slot of the scene is somebody who carries a lamp, or is worn or held by them.
    pub(super) fn carries(&self, slot: u32) -> bool {
        self.carried.binary_search(&slot).is_ok()
    }

    /// Say which of the things that rays meet are `carried`, by their numbers there and their places.
    /// Each lamp shines through those of its own carrier.
    pub(super) fn shine_through(&self, carried: &[(u32, [f32; 3])]) {
        if let Source::Traced(traced) = &self.source {
            let carriers = shone_through(&self.due, carried);
            traced
                .queue
                .write_buffer(&traced.carriers, 0, bytemuck::bytes_of(&carriers));
        }
    }

    /// The lamps whose maps are made for this picture.
    pub(super) fn reached(&self) -> LampsReached {
        LampsReached::new(
            self.due.maps[..self.due.count[0] as usize]
                .iter()
                .map(|lamp| lamp[0]),
        )
    }

    /// What the trace reads, or `None` where the maps are drawn.
    pub(super) fn bind_structure(
        &self,
        device: &wgpu::Device,
        tlas: &wgpu::Tlas,
    ) -> Option<wgpu::BindGroup> {
        let Source::Traced(traced) = &self.source else {
            return None;
        };
        Some(device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("lamp maps"),
            layout: &traced.layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: tlas.as_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: self.refresh.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::TextureView(&traced.distances),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: wgpu::BindingResource::TextureView(&traced.faces.image),
                },
                wgpu::BindGroupEntry {
                    binding: 4,
                    resource: traced.carriers.as_entire_binding(),
                },
            ],
        }))
    }

    pub(super) fn layout_entries(method: LampShadowMethod) -> Vec<wgpu::BindGroupLayoutEntry> {
        let stage = wgpu::ShaderStages::FRAGMENT;
        match method {
            LampShadowMethod::Traced => vec![
                binding::uniform(slots::LAMP_MAPS, stage, size_of::<LampMaps>() as u64),
                binding::texture(
                    slots::LAMP_MAP_DISTANCES,
                    stage,
                    wgpu::TextureSampleType::Float { filterable: false },
                    wgpu::TextureViewDimension::D2Array,
                ),
                binding::sampler(
                    slots::LAMP_MAP_SAMPLER,
                    stage,
                    wgpu::SamplerBindingType::NonFiltering,
                ),
            ],
            LampShadowMethod::Drawn => vec![binding::storage(
                slots::LAMP_MAP_DISTANCES,
                stage,
                true,
                drawn::MAP_BYTES,
            )],
        }
    }

    pub(super) fn bindings(&self) -> Vec<wgpu::BindGroupEntry<'_>> {
        match &self.source {
            Source::Traced(traced) => vec![
                wgpu::BindGroupEntry {
                    binding: slots::LAMP_MAPS,
                    resource: traced.lamps.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: slots::LAMP_MAP_DISTANCES,
                    resource: wgpu::BindingResource::TextureView(&traced.distances),
                },
                wgpu::BindGroupEntry {
                    binding: slots::LAMP_MAP_SAMPLER,
                    resource: wgpu::BindingResource::Sampler(&traced.sampler),
                },
            ],
            Source::Drawn(drawn) => vec![wgpu::BindGroupEntry {
                binding: slots::LAMP_MAP_DISTANCES,
                resource: drawn.maps.as_entire_binding(),
            }],
        }
    }
}

/// The number of the map that a lamp of a refresh has.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "the lane holds the number of a map"
)]
fn map_of(lamp: &[[f32; 4]; 5]) -> usize {
    lamp[1][3] as usize
}

/// The things that each lamp shines through, in the row of its map.
fn shone_through(due: &LampMapRefresh, carried: &[(u32, [f32; 3])]) -> LampCarriers {
    let mut carriers = LampCarriers {
        things: [[[u32::MAX; 4]; 16]; MAPS],
    };
    for lamp in &due.maps[..due.count[0] as usize] {
        let Some((at, carrier)) = faces::carrier(lamp) else {
            continue;
        };
        let row = carriers.things[map_of(lamp)].as_flattened_mut();
        let own = carried.iter().filter(|(_, foot)| carrier.holds(at, *foot));
        // Somebody who wears more than a row has places for is shaded by the rest.
        for (place, (thing, _)) in row.iter_mut().zip(own) {
            *place = *thing;
        }
    }
    carriers
}

/// What the passes that fill the maps read.
pub(super) struct Reads<'a> {
    /// The scene's rays, where the lamps' shadows are traced.
    pub(super) structure: Option<&'a ResourceId>,
    /// The casters' rows, meshes and presentation time.
    pub(super) casters: Vec<Access>,
    /// The simulation passes a contributed caster waits for.
    pub(super) after: &'a [usize],
}

/// Declare the passes that fill the maps before the forward pass reads them, and answer
/// with the image of the faces, which its recorder names.
pub(super) fn append_graph(
    graph: &mut FrameGraph,
    prepared_keys: &mut std::collections::BTreeSet<PipelineKey>,
    base_key: PipelineKey,
    reads: Reads<'_>,
    forward: &mut Vec<Access>,
) -> Result<ResourceId, RenderError> {
    let faces = faces::append_graph(graph, prepared_keys, base_key, reads.casters, reads.after)?;
    let key = PipelineRole::LampMaps.key(base_key);
    prepared_keys.insert(key);
    let Some(structure) = reads.structure else {
        let maps = drawn::append_graph(graph, base_key, key, faces.clone())?;
        forward.push(Access::new(
            maps,
            0..drawn::MAP_BYTES,
            AccessKind::StorageRead,
        ));
        return Ok(faces);
    };
    let maps = graph.resource(
        ResourceDescriptor::Texture {
            dimension: crate::graph::TextureKind::D2,
            width: SIDE,
            height: SIDE,
            layers: u32::try_from(MAPS).expect("a small count"),
            mips: 1,
            samples: 1,
            format: wgpu::TextureFormat::R32Float,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::STORAGE_BINDING,
        },
        ResourceScope::History {
            owner: 0x4c4d_0001,
            epoch: base_key.device_generation,
            initialized: true,
        },
    )?;
    graph.declare(
        PassKey::LampMaps,
        PassBody {
            scope: PassScope::View(1),
            pipeline: Some(key),
            accesses: vec![
                Access::new(structure.clone(), 0..1, AccessKind::RayQuery),
                Access::new(faces.clone(), 0..1, AccessKind::SampledRead),
                Access::new(maps.clone(), 0..1, AccessKind::StorageWrite),
            ],
            external_side_effect: true,
        },
    );
    forward.push(Access::new(maps, 0..1, AccessKind::SampledRead));
    Ok(faces)
}

impl super::SceneContext<'_> {
    /// Draw round the lamps that are due whatever their rays do not meet, or everything where there
    /// are no rays.
    pub(super) fn lamp_casters(&mut self, pass: &CompiledPass) -> Result<(), RenderError> {
        let prepared = self.prepared;
        let lamps = prepared
            .lamp_shadows
            .as_ref()
            .ok_or(RenderError::GraphPassMismatch)?;
        let mut beyond = Vec::new();
        if let Some(contribution) = self.contribution.as_deref() {
            contribution.casters_beyond_rays(&mut beyond);
        }
        let contribution = self.contribution.as_deref();
        let contribution =
            contribution.filter(|some| !beyond.is_empty() || some.shadow_bounds().is_some());
        let (refresh, faced) = match &lamps.source {
            Source::Traced(traced) => {
                let (refresh, faced) = faces::reached_first(&lamps.due, &beyond);
                traced
                    .queue
                    .write_buffer(&lamps.refresh, 0, bytemuck::bytes_of(&refresh));
                traced.faces.send(&traced.queue, &refresh, faced);
                (Some(refresh), faced)
            }
            Source::Drawn(drawn) => {
                let refresh = drawn.take_up(
                    &lamps.due,
                    prepared.lamp_casters(lamps),
                    contribution.is_some(),
                );
                (refresh, refresh.map_or(0, |refresh| refresh.count[0]))
            }
        };
        // Tile-based GPUs write no trustworthy time for a pass that draws nothing.
        let timings = self.timings.as_deref_mut().filter(|_| faced > 0);
        let mut render = pass
            .begin_render(
                self.encoder,
                [],
                Some(GraphDepthAttachment {
                    resource: self
                        .graph_ids
                        .lamp_faces
                        .as_ref()
                        .ok_or(RenderError::GraphPassMismatch)?,
                    range: 0..1,
                    view: &lamps.cube().image,
                    clear: 0.0,
                    renewed: false,
                }),
                self.generation,
                timings,
            )?
            .ok_or(RenderError::GraphPassMismatch)?;
        let Some(refresh) = refresh.filter(|_| faced > 0) else {
            return Ok(());
        };
        match (&lamps.source, contribution) {
            (Source::Traced(traced), Some(contribution)) => {
                traced.faces.draw_beyond_rays(
                    &mut render,
                    (&refresh, faced),
                    contribution,
                    &beyond,
                );
            }
            (Source::Traced(_), None) => {}
            (Source::Drawn(drawn), contribution) => {
                let buffers = prepared
                    .mesh_arena
                    .buffers()
                    .ok_or(RenderError::GraphPassMismatch)?;
                let scene = (prepared.history.read_group(), &buffers.indices);
                drawn.draw(&refresh, &mut render, scene, contribution);
            }
        }
        Ok(())
    }

    pub(super) fn lamp_maps(&mut self, pass: &CompiledPass) -> Result<(), RenderError> {
        let lamps = self
            .prepared
            .lamp_shadows
            .as_ref()
            .ok_or(RenderError::GraphPassMismatch)?;
        let group = match &lamps.source {
            Source::Traced(_) => Some(self.prepared.lamp_structure_group()?),
            Source::Drawn(_) => None,
        };
        let mut pass = pass
            .begin_compute(self.encoder, self.generation, self.timings.as_deref_mut())?
            .ok_or(RenderError::GraphPassMismatch)?;
        match &lamps.source {
            Source::Traced(traced) => {
                let count = lamps.due.count[0];
                pass.set_pipeline(&traced.trace);
                pass.set_bind_group(0, group.as_ref(), &[]);
                // With no lamp lit, one group that finds nothing to do still gives the pass its time.
                let side = if count == 0 { 1 } else { SIDE / GROUP };
                pass.dispatch_workgroups(side, side, count.max(1));
            }
            Source::Drawn(drawn) => drawn.fold(&mut pass),
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lamp(x: f32) -> SyntheticPointLight {
        SyntheticPointLight {
            position: [x, 0.0, 0.0],
            radius: 5.0,
            candela: [10.0; 3],
            ..SyntheticPointLight::DARK
        }
    }

    #[test]
    fn every_new_lamp_is_traced_at_once_and_the_rest_take_turns() {
        let lights: Vec<_> = (0..10_u8).map(|x| lamp(f32::from(x) * 3.0)).collect();
        let mut plan = Plan::default();
        let (maps, first) = plan.update(&lights, Vec3::ZERO, 4);
        assert_eq!(first.count[0], 10);
        assert!(maps.lamps[..10].iter().all(|lamp| lamp[3] >= 0.0));
        assert!(maps.lamps[10][3] < 0.0, "no lamp, no map");
        let mut turns = [0; 10];
        for _ in 0..16 {
            let (_, refresh) = plan.update(&lights, Vec3::ZERO, 4);
            assert_eq!(refresh.count[0], 4);
            for row in &refresh.maps[..4] {
                let at = row[0][0].to_bits();
                let which = lights
                    .iter()
                    .position(|light| light.position[0].to_bits() == at);
                turns[which.expect("a lamp")] += 1;
            }
        }
        assert_eq!(turns[..2], [16, 16], "the nearest lamps every time");
        assert!(
            turns[2..].is_sorted_by(|near, far| near >= far),
            "{turns:?}"
        );
        assert!(turns[2] >= 2 * turns[9] && turns[9] >= 1, "{turns:?}");
    }

    #[test]
    fn a_lamp_shines_through_its_own_carrier_and_through_nobody_elses() {
        let carried_by = |x: f32| {
            let mut lamp = lamp(x);
            lamp.position[1] = 1.4;
            lamp.carried = Some(crate::synthetic::CarriedLight {
                carrier: Some(crate::synthetic::Carrier {
                    foot: [x, 0.0, 0.0],
                    radius: 0.4,
                    // As large as somebody makes them.
                    height: 1.0e4,
                }),
                ..Default::default()
            });
            lamp
        };
        assert!(
            carried_by(0.0)
                .carried
                .is_some_and(crate::synthetic::CarriedLight::valid)
        );
        let lights = [carried_by(0.0), lamp(4.0), carried_by(8.0)];
        let (_, due) = Plan::default().update(&lights, Vec3::ZERO, 4);
        let people = [(7, [0.0; 3]), (9, [8.0, 1.0, 0.1]), (11, [4.0, 0.0, 0.0])];
        let carriers = shone_through(&due, &people);
        for (light, own) in lights.iter().zip([Some(7), None, Some(9)]) {
            let row = due
                .maps
                .iter()
                .find(|row| row[0][0].to_bits() == light.position[0].to_bits())
                .expect("a map");
            let things = carriers.things[map_of(row)].as_flattened();
            let shone: Vec<_> = things.iter().filter(|thing| **thing != u32::MAX).collect();
            assert_eq!(shone, own.iter().collect::<Vec<_>>());
        }
    }

    #[test]
    fn a_lamp_keeps_its_map_when_the_list_changes_and_reads_it_where_it_was_traced() {
        let mut plan = Plan::default();
        let (before, _) = plan.update(&[lamp(0.0), lamp(4.0)], Vec3::ZERO, 1);
        let (after, refresh) = plan.update(&[lamp(4.2)], Vec3::ZERO, 1);
        assert_eq!(after.lamps[0][3].to_bits(), before.lamps[1][3].to_bits());
        assert_eq!(refresh.count[0], 1, "it moved");
        assert!((after.lamps[0][0] - 4.2).abs() < 1e-6);
        let crowd: Vec<_> = (0..40_u8).map(|x| lamp(f32::from(x) * 3.0)).collect();
        let (maps, _) = plan.update(&crowd, Vec3::ZERO, 4);
        let mapped = maps.lamps.iter().filter(|lamp| lamp[3] >= 0.0).count();
        assert_eq!(mapped, MAPS, "the furthest have none");
        assert!(maps.lamps[39][3] < 0.0);
        let dark = SyntheticPointLight {
            candela: [0.0; 3],
            ..lamp(0.0)
        };
        assert_eq!(plan.update(&[dark], Vec3::ZERO, 4).1.count[0], 0);
    }
}
