//! Lamp shadows: a small map round each lamp of how far its light gets, traced before the forward
//! pass, which reads it.
//!
//! A ray from each pixel to each lamp costs as much as the rest of the picture several times over,
//! because a fragment shader that asks a ray query runs slowly whether or not it asks. A map costs
//! the same rays at any picture size, and its edges are soft.

use bytemuck::Zeroable;
use glam::Vec3;

use super::super::{RenderError, SyntheticPointLight};
use crate::binding;
use crate::contribution::{QualityInvalidation, QualityKnob, QualitySettings};
use crate::graph::{
    Access, AccessKind, CompiledPass, FrameGraph, PassBody, PassScope, PipelineKey,
    ResourceDescriptor, ResourceId, ResourceScope,
};
use crate::light_group as slots;
use crate::pass_key::{PassKey, PipelineRole};
use crate::records::{LampMapRefresh, LampMaps};
use crate::runtime::{DeviceSite, PipelineInput};

/// The most lamps with a map. The rest shine through what is in their way.
pub(in crate::synthetic) const MAPS: usize = 32;
/// Texels along a map's side, its gutter included.
const SIDE: u32 = 256;
/// The shader's workgroup side.
const GROUP: u32 = 8;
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
    /// trace again: the two lamps that matter most, then those that moved, then the oldest. A lamp
    /// with no map yet is always traced, so none shines through a wall for a picture first.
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
        let matters = |light: &SyntheticPointLight| {
            let away = (Vec3::from_array(light.position) - eye).length_squared();
            Vec3::from_array(light.candela).max_element() / (1.0 + away)
        };
        let mut lit: Vec<_> = lights
            .iter()
            .enumerate()
            .take(maps.lamps.len())
            .filter(|(_, light)| light.radius > 0.0 && light.candela != [0.0; 3])
            .collect();
        lit.sort_by(|(_, a), (_, b)| matters(b).total_cmp(&matters(a)));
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
                let traced = self.held[map].map_or(0, |held| held.traced);
                Some((urgency, traced, map, light))
            })
            .collect();
        due.sort_by_key(|&(urgency, traced, ..)| (urgency, traced));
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
            *row = [
                [x, y, z, light.radius],
                [
                    light.bulb,
                    f32::from(u8::try_from(map).unwrap_or(0)),
                    0.0,
                    0.0,
                ],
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

/// The maps, the pass that traces them and what the forward pass reads.
pub(in crate::synthetic) struct LampShadows {
    pub(in crate::synthetic) settings: QualitySettings,
    plan: Plan,
    count: u32,
    lamps: wgpu::Buffer,
    refresh: wgpu::Buffer,
    distances: wgpu::TextureView,
    sampler: wgpu::Sampler,
    layout: PipelineInput<wgpu::BindGroupLayout>,
    trace: crate::runtime::ComputePipeline,
}

impl LampShadows {
    pub(in crate::synthetic) const KNOB: &str = "lamp maps";

    pub(in crate::synthetic) fn new(device: &DeviceSite) -> Self {
        let settings = QualitySettings::new(vec![QualityKnob {
            name: Self::KNOB.into(),
            effect: "Lamp shadow maps traced again for each picture",
            value: 8,
            range: 1..=u32::try_from(MAPS).expect("a small count"),
            invalidation: QualityInvalidation::None,
            governor_steps: None,
        }])
        .expect("valid lamp shadow control");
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
            module: &crate::shaders::compile_lamp_maps(device),
            entry_point: Some("trace"),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            cache: None,
        });
        let uniform = |label, size| {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(label),
                size,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            })
        };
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
            settings,
            plan: Plan::default(),
            count: 0,
            lamps: uniform("lamp map places", size_of::<LampMaps>() as u64),
            refresh: uniform("lamp map refresh", size_of::<LampMapRefresh>() as u64),
            distances,
            sampler: device.create_sampler(&wgpu::SamplerDescriptor {
                label: Some("lamp maps"),
                ..Default::default()
            }),
            layout,
            trace,
        }
    }

    /// Choose this picture's maps.
    pub(in crate::synthetic) fn update(
        &mut self,
        queue: &wgpu::Queue,
        lights: &[SyntheticPointLight],
        eye: Vec3,
    ) {
        let most = self.settings.knobs()[0].value as usize;
        let (maps, refresh) = self.plan.update(lights, eye, most);
        self.count = refresh.count[0];
        queue.write_buffer(&self.lamps, 0, bytemuck::bytes_of(&maps));
        queue.write_buffer(&self.refresh, 0, bytemuck::bytes_of(&refresh));
    }

    pub(in crate::synthetic) fn commit(&mut self) -> QualityInvalidation {
        self.settings.commit()
    }

    pub(super) fn bind_structure(
        &self,
        device: &wgpu::Device,
        tlas: &wgpu::Tlas,
    ) -> wgpu::BindGroup {
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("lamp maps"),
            layout: &self.layout,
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
                    resource: wgpu::BindingResource::TextureView(&self.distances),
                },
            ],
        })
    }

    pub(in crate::synthetic) fn layout_entries() -> [wgpu::BindGroupLayoutEntry; 3] {
        let stage = wgpu::ShaderStages::FRAGMENT;
        [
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
        ]
    }

    pub(in crate::synthetic) fn bindings(&self) -> [wgpu::BindGroupEntry<'_>; 3] {
        [
            wgpu::BindGroupEntry {
                binding: slots::LAMP_MAPS,
                resource: self.lamps.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: slots::LAMP_MAP_DISTANCES,
                resource: wgpu::BindingResource::TextureView(&self.distances),
            },
            wgpu::BindGroupEntry {
                binding: slots::LAMP_MAP_SAMPLER,
                resource: wgpu::BindingResource::Sampler(&self.sampler),
            },
        ]
    }
}

/// Declare the pass that traces the maps, between the structure's build and the forward pass.
pub(in crate::synthetic) fn append_graph(
    graph: &mut FrameGraph,
    prepared_keys: &mut std::collections::BTreeSet<PipelineKey>,
    base_key: PipelineKey,
    structure: &ResourceId,
    forward: &mut Vec<Access>,
) -> Result<(), RenderError> {
    let key = PipelineRole::LampMaps.key(base_key);
    prepared_keys.insert(key);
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
                Access::new(maps.clone(), 0..1, AccessKind::StorageWrite),
            ],
            external_side_effect: true,
        },
    );
    forward.push(Access::new(maps, 0..1, AccessKind::SampledRead));
    Ok(())
}

impl super::super::SceneContext<'_> {
    pub(in crate::synthetic) fn lamp_maps(
        &mut self,
        pass: &CompiledPass,
    ) -> Result<(), RenderError> {
        let lamps = self
            .prepared
            .lamp_shadows
            .as_ref()
            .ok_or(RenderError::GraphPassMismatch)?;
        let group = self.prepared.lamp_structure_group()?;
        let mut pass = pass
            .begin_compute(self.encoder, self.generation, self.timings.as_deref_mut())?
            .ok_or(RenderError::GraphPassMismatch)?;
        pass.set_pipeline(&lamps.trace);
        pass.set_bind_group(0, &group, &[]);
        // With no lamp lit, one group that finds nothing to do still gives the pass its time.
        let side = if lamps.count == 0 { 1 } else { SIDE / GROUP };
        pass.dispatch_workgroups(side, side, lamps.count.max(1));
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
        let mut seen = std::collections::BTreeSet::new();
        for _ in 0..4 {
            let (_, refresh) = plan.update(&lights, Vec3::ZERO, 4);
            assert_eq!(refresh.count[0], 4);
            for row in &refresh.maps[..4] {
                seen.insert(row[0][0].to_bits());
            }
            assert!(refresh.maps[0][0][0] <= 3.0, "the nearest lamps every time");
        }
        assert_eq!(seen.len(), 10, "and every other within a few pictures");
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
