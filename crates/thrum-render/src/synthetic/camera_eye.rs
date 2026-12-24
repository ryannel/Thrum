//! The camera's eye: a reading of how bright the picture is, taken after reconstruction and
//! eased over time, that the next picture's exposure follows.
//!
//! The incident meter of [`exposure`](super::exposure) reads the Sun and the sky on open ground,
//! which is right outdoors and blind to a roof or a lamp. The eye corrects it only where the
//! picture is stops away from what that light would show, so open daylight keeps its exposure.

use super::RenderError;
use crate::binding;
use crate::graph::{
    Access, AccessKind, CompiledPass, FrameGraph, PassBody, PassScope, PipelineKey, ResourceId,
};
use crate::pass_key::{PassKey, PipelineRole};
use crate::records::{Eye, EyeStep};
use crate::runtime::{DeviceSite, PipelineInput};
use crate::shaders::Shader;

/// Bytes of the settled reading and what it was held against.
pub(crate) const STATE_BYTES: u64 = size_of::<Eye>() as u64;
const STEP_BYTES: u64 = size_of::<EyeStep>() as u64;
/// The longest step the eye takes for one picture.
const LONGEST_STEP: f32 = 0.25;

/// Allocate the reading. Zero says that the eye has not settled, and moves no exposure.
pub(crate) fn allocate_state(device: &wgpu::Device) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("camera eye"),
        size: STATE_BYTES,
        usage: wgpu::BufferUsages::STORAGE
            | wgpu::BufferUsages::UNIFORM
            | wgpu::BufferUsages::COPY_SRC,
        mapped_at_creation: false,
    })
}

/// The meter's pipeline and buffers for the device's lifetime.
#[derive(Clone)]
pub(crate) struct EyePipelines {
    meter: crate::runtime::ComputePipeline,
    layout: PipelineInput<wgpu::BindGroupLayout>,
    step: wgpu::Buffer,
    state: wgpu::Buffer,
    policy: wgpu::Buffer,
}

impl EyePipelines {
    pub(super) fn new(device: &DeviceSite, exposure: &super::ExposureResolve) -> Self {
        let shader = Shader::CameraEye.compile(device, "camera eye");
        let stage = wgpu::ShaderStages::COMPUTE;
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("camera eye"),
            entries: &[
                binding::texture(
                    0,
                    stage,
                    wgpu::TextureSampleType::Float { filterable: false },
                    wgpu::TextureViewDimension::D2,
                ),
                binding::storage(1, stage, false, super::exposure::SAMPLE_BYTES),
                binding::uniform(2, stage, STEP_BYTES),
                binding::storage(3, stage, false, STATE_BYTES),
                binding::uniform(4, stage, super::exposure::POLICY_BYTES),
            ],
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("camera eye"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let meter = device.compute(&wgpu::ComputePipelineDescriptor {
            label: Some("camera eye"),
            layout: Some(&pipeline_layout),
            module: &shader,
            entry_point: Some("meter"),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            cache: None,
        });
        let step = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("camera eye step"),
            size: STEP_BYTES,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        Self {
            meter,
            layout,
            step,
            state: exposure.eye.clone(),
            policy: exposure.policy.clone(),
        }
    }

    /// Say how long ago the last picture was, whether this one follows it at all, and how many
    /// times as bright as it is this one draws its sky.
    pub(crate) fn update(&self, queue: &wgpu::Queue, seconds: f32, cut: bool, sky: f32) {
        let step = EyeStep {
            seconds: seconds.clamp(0.0, LONGEST_STEP),
            snap: f32::from(u8::from(cut)),
            // A bright part of the sky is lifted less, so a reading holds about half of it.
            lifted: 0.5 * sky.log2(),
            padding: 0.0,
        };
        queue.write_buffer(&self.step, 0, bytemuck::bytes_of(&step));
    }
}

/// Declare the meter on the picture that bloom and the display read. Returns the pass, which the
/// display must follow: after a cut it corrects the exposure that the display shows with.
pub(crate) fn append_graph(
    graph: &mut FrameGraph,
    prepared_keys: &mut std::collections::BTreeSet<PipelineKey>,
    base_key: PipelineKey,
    (picture, producer): (&ResourceId, usize),
    exposure: &ResourceId,
) -> Result<usize, RenderError> {
    let key = PipelineRole::CameraEye.key(base_key);
    prepared_keys.insert(key);
    let pass = graph.declare(
        PassKey::CameraEye,
        PassBody {
            scope: PassScope::View(1),
            pipeline: Some(key),
            accesses: vec![
                Access::new(picture.clone(), 0..1, AccessKind::SampledRead),
                Access::new(
                    exposure.clone(),
                    0..super::exposure::SAMPLE_BYTES,
                    AccessKind::UniformRead,
                ),
            ],
            // The reading outlives the picture. Only the next one's exposure uses it.
            external_side_effect: true,
        },
    );
    graph.select_producer(producer, pass, picture)?;
    Ok(pass)
}

/// One target's bind groups, for each side of the exposure history.
pub(crate) struct EyeTarget {
    groups: [wgpu::BindGroup; 2],
}

impl EyeTarget {
    pub(crate) fn new(
        device: &wgpu::Device,
        pipelines: &EyePipelines,
        picture: &wgpu::TextureView,
        samples: &[wgpu::Buffer; 2],
    ) -> Self {
        let groups = std::array::from_fn(|side| {
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("camera eye"),
                layout: &pipelines.layout,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: wgpu::BindingResource::TextureView(picture),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: samples[side].as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 2,
                        resource: pipelines.step.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 3,
                        resource: pipelines.state.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 4,
                        resource: pipelines.policy.as_entire_binding(),
                    },
                ],
            })
        });
        Self { groups }
    }
}

impl super::SceneContext<'_> {
    pub(super) fn camera_eye(&mut self, pass: &CompiledPass) -> Result<(), RenderError> {
        let (Some(pipelines), Some(target)) = (&self.prepared.eye, &self.target.eye) else {
            return Err(RenderError::GraphPassMismatch);
        };
        let mut pass = pass
            .begin_compute(self.encoder, self.generation, self.timings.as_deref_mut())?
            .ok_or(RenderError::GraphPassMismatch)?;
        pass.set_pipeline(&pipelines.meter);
        pass.set_bind_group(0, &target.groups[self.exposure_side], &[]);
        pass.dispatch_workgroups(1, 1, 1);
        Ok(())
    }
}
