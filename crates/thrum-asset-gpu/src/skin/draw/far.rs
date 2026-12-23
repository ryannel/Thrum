//! One stable input slot per placement. Each submitted view compacts its own
//! visible slots and carries its own previous sample on the device.
use super::{Instance, LABEL, Pipelines};
use crate::{AnimationStats, CookedDrawPath};
use bytemuck::{Pod, Zeroable};
use std::{cell::RefCell, sync::Arc};
use thrum_render::{
    binding,
    contribution::{ContributionFrame, SecondaryViewFrame, SunLayerKey},
    runtime::DeviceSite,
};
use wgpu::{BufferUsages as U, ShaderStages as S};

const RECORD: &str = include_str!("../far.wgsl");
const TEXTURE: &str = include_str!("../texture.wgsl");
pub(super) fn shader(shadow: bool) -> String {
    let entry = if shadow {
        include_str!("../far_shadow.wgsl")
    } else {
        include_str!("../far_forward.wgsl")
    };
    format!("{RECORD}\n{TEXTURE}\n{entry}")
}

pub(crate) use crate::records::FarRecord as Record;

#[derive(Clone, Copy, PartialEq)]
pub(super) enum View {
    Camera(Option<usize>),
    Sun(SunLayerKey),
}

/// A camera selects by sphere against its seven normalised planes. A Sun
/// pass instead selects from the layer memberships obtained during admission.
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Selection {
    options: [u32; 4],
    planes: [[f32; 4]; 7],
}

impl Selection {
    fn new(
        index: usize,
        indirect: bool,
        view: View,
        frame: &ContributionFrame,
        views: &[SecondaryViewFrame],
        radius: f32,
    ) -> Self {
        let mut result = Self {
            options: [
                u32::try_from(index).expect("bounded view count"),
                u32::from(indirect),
                u32::from(frame.history_reset),
                0,
            ],
            planes: [[0.; 4]; 7],
        };
        let matrix = match view {
            View::Sun(_) => return result,
            View::Camera(None) => frame.view_proj,
            View::Camera(Some(slot)) => {
                let record = views
                    .iter()
                    .find(|v| v.index == slot)
                    .expect("active camera")
                    .record;
                if record.options[0] != 0. {
                    result.planes[6] = record.clip_plane;
                }
                record.view_proj
            }
        };
        result.options[3] = radius.to_bits();
        let [x, y, z, w] = glam::Mat4::from_cols_array_2d(&matrix)
            .transpose()
            .to_cols_array_2d()
            .map(glam::Vec4::from);
        for (out, p) in result
            .planes
            .iter_mut()
            .zip([w + x, w - x, w + y, w - y, z, w - z])
        {
            *out = (p / p.truncate().length().max(f32::EPSILON)).into();
        }
        result
    }
}

pub(super) struct Far {
    pub render: Box<Pipelines>,
    layout: wgpu::BindGroupLayout,
    select: thrum_render::runtime::ComputePipeline,
    path: CookedDrawPath,
}

impl Far {
    pub(super) fn new(
        device: &DeviceSite,
        render: Pipelines,
        flags: Option<wgpu::DownlevelFlags>,
    ) -> Self {
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some(LABEL),
            entries: &[
                binding::storage(0, S::COMPUTE, true, 0),
                binding::storage(1, S::COMPUTE, false, 0),
                binding::storage(2, S::COMPUTE, false, 0),
                binding::storage(3, S::COMPUTE, false, 0),
                binding::uniform(4, S::COMPUTE, size_of::<Selection>() as u64),
            ],
        });
        let pipeline = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some(LABEL),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some(LABEL),
            source: wgpu::ShaderSource::Wgsl(
                format!("{RECORD}\n{}", include_str!("../select.wgsl")).into(),
            ),
        });
        let select = device.compute(&wgpu::ComputePipelineDescriptor {
            label: Some(LABEL),
            layout: Some(&pipeline),
            module: &module,
            entry_point: Some("select_far"),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            cache: None,
        });
        Self {
            render: Box::new(render),
            layout: layout.into_raw(),
            select,
            path: CookedDrawPath::select(flags),
        }
    }
}

struct List {
    view: View,
    select: wgpu::BindGroup,
    draw: wgpu::BindGroup,
    args: wgpu::Buffer,
    params: wgpu::Buffer,
    active: bool,
}

pub(super) struct Batch {
    members: Vec<usize>,
    records: Vec<Record>,
    input: wgpu::Buffer,
    texture: wgpu::TextureView,
    lists: Vec<List>,
    indirect: bool,
}

pub(crate) fn args_usage(path: CookedDrawPath) -> U {
    if path == CookedDrawPath::Indirect {
        U::STORAGE | U::COPY_DST | U::INDIRECT
    } else {
        U::STORAGE
    }
}

fn buffer(device: &wgpu::Device, size: u64, usage: U) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor {
        label: Some(LABEL),
        size,
        usage,
        mapped_at_creation: false,
    })
}

impl Batch {
    fn list(&self, device: &wgpu::Device, far: &Far, view: View) -> List {
        let pairs = buffer(device, 2 * self.input.size(), U::STORAGE);
        let history = buffer(device, self.input.size(), U::STORAGE);
        let args = buffer(device, 20, args_usage(far.path));
        let params = buffer(
            device,
            size_of::<Selection>() as u64,
            U::UNIFORM | U::COPY_DST,
        );
        let mut binding = 0;
        let entries = [&self.input, &pairs, &args, &history, &params].map(|b| {
            let entry = wgpu::BindGroupEntry {
                binding,
                resource: b.as_entire_binding(),
            };
            binding += 1;
            entry
        });
        let select = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some(LABEL),
            layout: &far.layout,
            entries: &entries,
        });
        let draw = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some(LABEL),
            layout: &far.render.layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 4,
                    resource: pairs.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 5,
                    resource: wgpu::BindingResource::TextureView(&self.texture),
                },
            ],
        });
        List {
            view,
            select,
            draw,
            args,
            params,
            active: false,
        }
    }

    pub(super) fn has_active_lists(&self) -> bool {
        self.lists.iter().any(|l| l.active)
    }

    fn count(&self) -> u32 {
        u32::try_from(self.members.len()).expect("storage buffer capacity")
    }

    fn stage(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        far: &Far,
        instances: &[Instance],
        frame: &ContributionFrame,
        views: &[SecondaryViewFrame],
        stats: &mut AnimationStats,
    ) {
        for list in &mut self.lists {
            list.active = false;
        }
        let cameras = std::iter::once(View::Camera(None))
            .chain(views.iter().map(|v| View::Camera(Some(v.index))));
        let layers = frame
            .sun_layers
            .as_slice()
            .iter()
            .chain(views.iter().flat_map(|v| v.sun_layers.as_slice()))
            .map(|l| View::Sun(l.key));
        for view in cameras.chain(layers) {
            let index = self
                .lists
                .iter()
                .position(|l| l.view == view)
                .unwrap_or_else(|| {
                    self.lists.push(self.list(device, far, view));
                    self.lists.len() - 1
                });
            let list = &mut self.lists[index];
            list.active = true;
            let radius = instances[self.members[0]].resident.product.radius()
                + thrum_asset::animation::MAX_BODY_DROP
                + thrum_asset::animation::MAX_REACH_CORRECTION;
            let params = Selection::new(index, self.indirect, view, frame, views, radius);
            queue.write_buffer(&list.params, 0, bytemuck::bytes_of(&params));
            if self.indirect {
                queue.write_buffer(
                    &list.args,
                    0,
                    bytemuck::cast_slice(&[instances[self.members[0]].resident.count, 0, 0, 0, 0]),
                );
            }
        }
        self.records.clear();
        for &idx in &self.members {
            let instance = &instances[idx];
            let Some(mut record) = instance.far.get() else {
                self.records.push(Record::zeroed());
                continue;
            };
            for (i, list) in self.lists.iter().enumerate() {
                if list.active
                    && let View::Sun(key) = list.view
                    && instance.requests.borrow().casts(key)
                {
                    record.views[i / 32] |= 1 << (i % 32);
                }
            }
            self.records.push(record);
        }
        let bytes = Record::stage(&self.records, stats, far.path);
        queue.write_buffer(&self.input, 0, bytes);
    }
}

pub(crate) fn bind(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    pipelines: &Pipelines,
    instances: &mut [Instance],
) {
    let Some(far) = &pipelines.far else { return };
    let mut groups: Vec<Vec<usize>> = Vec::new();
    for (i, item) in instances.iter().enumerate() {
        if !item.placement.tiers
            || item
                .resident
                .locomotion
                .as_ref()
                .and_then(|r| r.set().pose_texture())
                .is_none()
        {
            continue;
        }
        let g = &item.placement.geometry;
        if let Some(group) = groups.iter_mut().find(|group| {
            let other = &instances[group[0]];
            let h = &other.placement.geometry;
            Arc::ptr_eq(&item.resident, &other.resident)
                && g.texture == h.texture
                && g.detail_normal == h.detail_normal
                && g.occlusion_texture == h.occlusion_texture
                && g.occlusion.to_bits() == h.occlusion.to_bits()
                && g.transmission.to_bits() == h.transmission.to_bits()
                && g.transmission_colour.map(f32::to_bits)
                    == h.transmission_colour.map(f32::to_bits)
                && g.material == h.material
        }) {
            group.push(i);
        } else {
            groups.push(vec![i]);
        }
    }
    for members in groups {
        let first = members[0];
        let rig = instances[first]
            .resident
            .locomotion
            .as_ref()
            .expect("grouped rig");
        let matrices = rig.set().pose_texture().expect("grouped rows");
        let width = u32::try_from(rig.joint_count() * 4).expect("bounded joints");
        let height = u32::try_from(matrices.len() / rig.joint_count()).expect("bounded rows");
        let size = wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        };
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some(LABEL),
            size,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba32Float,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        queue.write_texture(
            texture.as_image_copy(),
            bytemuck::cast_slice(matrices),
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(width * 16),
                rows_per_image: None,
            },
            size,
        );
        let input = buffer(
            device,
            (members.len() * size_of::<Record>()) as u64,
            U::STORAGE | U::COPY_DST,
        );
        instances[first].batch = Some(RefCell::new(Batch {
            records: Vec::with_capacity(members.len()),
            members,
            input,
            texture: texture.create_view(&wgpu::TextureViewDescriptor::default()),
            lists: Vec::new(),
            indirect: far.path == CookedDrawPath::Indirect,
        }));
    }
}

impl Pipelines {
    pub(crate) fn stage_far(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        instances: &[Instance],
        frame: &ContributionFrame,
        views: &[SecondaryViewFrame],
        stats: &mut AnimationStats,
    ) {
        if let Some(far) = &self.far {
            for batch in instances.iter().filter_map(|i| i.batch.as_ref()) {
                batch
                    .borrow_mut()
                    .stage(device, queue, far, instances, frame, views, stats);
            }
        }
    }

    pub(crate) fn select_far(&self, instances: &[Instance], pass: &mut wgpu::ComputePass<'_>) {
        if let Some(far) = &self.far {
            pass.set_pipeline(&far.select);
            for batch in instances.iter().filter_map(|i| i.batch.as_ref()) {
                let batch = batch.borrow();
                for list in batch.lists.iter().filter(|l| l.active) {
                    pass.set_bind_group(0, &list.select, &[]);
                    pass.dispatch_workgroups(batch.count().div_ceil(64), 1, 1);
                }
            }
        }
    }

    pub(super) fn draw_far(
        &self,
        instances: &[Instance],
        pass: &mut wgpu::RenderPass<'_>,
        view: View,
        pipeline: impl FnOnce(&Pipelines) -> Option<&thrum_render::runtime::RenderPipeline>,
    ) -> usize {
        let Some(pipeline) = self.far.as_ref().and_then(|far| pipeline(&far.render)) else {
            return 0;
        };
        let mut draws = 0;
        for instance in instances {
            let Some(batch) = &instance.batch else {
                continue;
            };
            let batch = batch.borrow();
            let Some(list) = batch.lists.iter().find(|l| l.active && l.view == view) else {
                continue;
            };
            pass.set_pipeline(pipeline);
            if matches!(view, View::Camera(_)) {
                pass.set_bind_group(2, &instance.material, &[]);
                pass.set_bind_group(3, &list.draw, &[]);
            } else {
                pass.set_bind_group(1, &list.draw, &[]);
            }
            pass.set_vertex_buffer(0, instance.resident.vertices.slice(..));
            pass.set_index_buffer(
                instance.resident.indices.slice(..),
                wgpu::IndexFormat::Uint32,
            );
            if batch.indirect {
                pass.draw_indexed_indirect(&list.args, 0);
            } else {
                pass.draw_indexed(0..instance.resident.count, 0, 0..batch.count());
            }
            draws += 1;
        }
        draws
    }
}
