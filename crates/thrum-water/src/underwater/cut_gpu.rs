use super::{Plane, RestMesh, history::History};
use thrum_render::{
    binding,
    contribution::{AfterOpaqueKind, AfterOpaquePass, EffectCadence, SceneSurface},
    runtime::DeviceSite,
};

pub(crate) const COVER: u32 = 64;
pub(crate) const BED_COLUMNS: u32 = 3;
pub(crate) const FACES: u64 = 32_768;
const CELL_BYTES: u64 = 16;
const FACE_BYTES: u64 = 80;
pub(crate) const OUTPUT: u32 = 22;
const MESH: u32 = 23;
const INPUT: u32 = 24;

#[derive(Clone)]
pub(crate) struct Buffers {
    input: wgpu::Buffer,
    output: wgpu::Buffer,
}

impl Buffers {
    pub(crate) fn new(
        device: &DeviceSite,
        rest: &RestMesh,
        vertex_bytes: u64,
    ) -> Result<Self, String> {
        let create = |label, size, usage| {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(label),
                size,
                usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST | usage,
                mapped_at_creation: false,
            })
        };
        let input_bytes = 32 + rest.cell_capacity() * CELL_BYTES;
        let bed_bytes = u64::from(BED_COLUMNS * COVER) * 16;
        let output_bytes = 16 + bed_bytes + FACES * FACE_BYTES;
        if input_bytes.max(output_bytes).max(vertex_bytes)
            > device.limits().max_storage_buffer_binding_size
        {
            return Err("the lens mesh exceeds the device's storage binding size".into());
        }
        Ok(Self {
            input: create("lens rest cells", input_bytes, wgpu::BufferUsages::empty()),
            output: create(
                "lens displaced faces",
                output_bytes,
                wgpu::BufferUsages::VERTEX,
            ),
        })
    }

    pub(crate) fn render_bindings() -> [wgpu::BindGroupLayoutEntry; 3] {
        [OUTPUT, MESH, INPUT]
            .map(|slot| binding::storage(slot, wgpu::ShaderStages::FRAGMENT, true, 0))
    }

    pub(crate) fn render_entries<'a>(
        &'a self,
        mesh: &'a wgpu::Buffer,
    ) -> [wgpu::BindGroupEntry<'a>; 3] {
        [(OUTPUT, &self.output), (MESH, mesh), (INPUT, &self.input)].map(|(binding, buffer)| {
            wgpu::BindGroupEntry {
                binding,
                resource: buffer.as_entire_binding(),
            }
        })
    }
}

pub(crate) fn vertex_field(entry: &wgpu::BindGroupLayoutEntry) -> bool {
    entry.binding < 33
        && (entry.visibility.contains(wgpu::ShaderStages::VERTEX)
            || [MESH, INPUT].contains(&entry.binding))
}

pub(crate) struct Cut {
    buffers: Buffers,
    field: wgpu::BindGroup,
    work: wgpu::BindGroup,
    pipeline: wgpu::ComputePipeline,
    resolve: wgpu::ComputePipeline,
    resolve_field: wgpu::BindGroup,
    resolve_output: wgpu::BindGroup,
    #[cfg(not(target_arch = "wasm32"))]
    output_layout: wgpu::BindGroupLayout,
    cells: Vec<[u32; 4]>,
}

impl Cut {
    pub(crate) fn output(&self) -> &wgpu::Buffer {
        &self.buffers.output
    }

    pub(crate) fn render_entries<'a>(
        &'a self,
        mesh: &'a wgpu::Buffer,
    ) -> [wgpu::BindGroupEntry<'a>; 3] {
        self.buffers.render_entries(mesh)
    }

    pub(crate) fn resource_bytes(&self) -> [(String, u64); 2] {
        [
            ("lens rest cells".into(), self.buffers.input.size()),
            ("lens displaced faces".into(), self.buffers.output.size()),
        ]
    }
    pub(crate) fn new(
        surface: &SceneSurface<'_>,
        shader: &wgpu::ShaderModule,
        buffers: Buffers,
        entries: &[wgpu::BindGroupLayoutEntry],
        bindings: &[wgpu::BindGroupEntry<'_>],
        history: &History,
    ) -> Self {
        let device = surface.device;
        let stages = wgpu::ShaderStages::COMPUTE;
        let field_group = |resolve: bool| {
            let field_entries: Vec<_> = entries
                .iter()
                .filter(|entry| {
                    vertex_field(entry)
                        || entry.binding == 14
                        || resolve && [OUTPUT, History::PARAMETERS].contains(&entry.binding)
                })
                .map(|entry| wgpu::BindGroupLayoutEntry {
                    visibility: stages,
                    ..*entry
                })
                .collect();
            let field_bindings: Vec<_> = bindings
                .iter()
                .filter(|entry| {
                    field_entries
                        .iter()
                        .any(|layout| layout.binding == entry.binding)
                })
                .cloned()
                .collect();
            let field_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("lens vertex fields"),
                entries: &field_entries,
            });
            let field = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("lens vertex fields"),
                layout: &field_layout,
                entries: &field_bindings,
            });
            (field_layout, field)
        };
        let (field_layout, field) = field_group(false);
        let (resolve_layout, resolve_field) = field_group(true);
        let work_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("lens cut input and output"),
            entries: &[binding::storage(25, stages, false, 0)],
        });
        let work = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("lens cut input and output"),
            layout: &work_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 25,
                resource: buffers.output.as_entire_binding(),
            }],
        });
        let inputs = Self::declaration(0).input_layout(device);
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("water lens cut"),
            immediate_size: 0,
            bind_group_layouts: &[
                Some(surface.view_layout),
                Some(&inputs),
                Some(&work_layout),
                Some(&field_layout),
            ],
        });
        let pipeline = device.compute(&wgpu::ComputePipelineDescriptor {
            label: Some("water lens cut"),
            layout: Some(&layout),
            module: shader,
            entry_point: Some("displace_lens_faces"),
            cache: None,
            compilation_options: wgpu::PipelineCompilationOptions::default(),
        });
        let output_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("lens coverage output"),
            entries: &[History::output_layout()],
        });
        let resolve_output = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("lens coverage output"),
            layout: &output_layout,
            entries: &[history.output_entry()],
        });
        let resolve_inputs = History::resolve_pass().input_layout(device);
        let resolve_pipeline_layout =
            device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("water lens coverage"),
                immediate_size: 0,
                bind_group_layouts: &[
                    Some(surface.view_layout),
                    Some(&resolve_inputs),
                    Some(&output_layout),
                    Some(&resolve_layout),
                ],
            });
        let resolve = device.compute(&wgpu::ComputePipelineDescriptor {
            label: Some("water lens coverage"),
            layout: Some(&resolve_pipeline_layout),
            module: shader,
            entry_point: Some("resolve_lens_coverage"),
            cache: None,
            compilation_options: wgpu::PipelineCompilationOptions::default(),
        });
        Self {
            buffers,
            field,
            work,
            pipeline,
            resolve,
            resolve_field,
            resolve_output,
            #[cfg(not(target_arch = "wasm32"))]
            output_layout: output_layout.into_raw(),
            cells: Vec::new(),
        }
    }

    pub(crate) fn declaration(gather_index: usize) -> AfterOpaquePass {
        AfterOpaquePass {
            name: "water lens cut".into(),
            kind: AfterOpaqueKind::Compute,
            cadence: EffectCadence::Skippable,
            accesses: Vec::new(),
            depth: false,
            write_depth: false,
            refraction: false,
            images: crate::optics::sampled(gather_index),
        }
    }

    #[expect(
        clippy::cast_possible_truncation,
        reason = "lens corners originate in f32"
    )]
    pub(crate) fn record(
        &mut self,
        queue: &wgpu::Queue,
        frame: &thrum_render::contribution::ContributionFrame,
        mesh: &RestMesh,
        admitted: bool,
        horizontal: f64,
        hollows: Option<&crate::prepare::hollow_tiles::HollowTiles>,
    ) {
        self.cells.clear();
        if !admitted {
            return;
        }
        let plane = Plane::new(frame);
        let bounds = plane.bounds();
        let anchor = [frame.camera[0].floor(), frame.camera[2].floor()].map(f64::from);
        let [lo, hi] = bounds;
        let expanded = [lo.map(|v| v - horizontal), hi.map(|v| v + horizontal)];
        self.cells.extend(mesh.cells(expanded, anchor, hollows));
        let count = u32::try_from(self.cells.len()).expect("bounded lens cells");
        queue.write_buffer(&self.buffers.output, 0, bytemuck::bytes_of(&[0u32; 2]));
        if count > 0 {
            // Leave room for rounding in the GPU's near-plane unprojection.
            let lowest = plane.lowest as f32;
            let wet_floor = if lowest.is_finite() {
                lowest - (lowest.abs() * (32.0 * f32::EPSILON)).max(0.001)
            } else {
                f32::NEG_INFINITY
            };
            queue.write_buffer(
                &self.buffers.input,
                0,
                bytemuck::bytes_of(&[
                    count,
                    count.div_ceil(COVER).min(256) * COVER,
                    wet_floor.to_bits(),
                    0,
                ]),
            );
            queue.write_buffer(
                &self.buffers.input,
                16,
                bytemuck::bytes_of(&bounds.map(|p| p.map(|v| v as f32))),
            );
            queue.write_buffer(&self.buffers.input, 32, bytemuck::cast_slice(&self.cells));
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn resize_writer(
        &self,
    ) -> impl FnOnce(&DeviceSite, &History) -> wgpu::BindGroup + use<> {
        let layout = self.output_layout.clone();
        move |device, history| {
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("lens coverage output"),
                layout: &layout,
                entries: &[history.output_entry()],
            })
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn install_writer(&mut self, group: wgpu::BindGroup) {
        self.resolve_output = group;
    }

    pub(crate) fn runs(&self) -> bool {
        !self.cells.is_empty()
    }

    pub(crate) fn resolve(&self, pass: &mut wgpu::ComputePass<'_>, [width, height]: [u32; 2]) {
        pass.set_pipeline(&self.resolve);
        pass.set_bind_group(2, &self.resolve_output, &[]);
        pass.set_bind_group(3, &self.resolve_field, &[]);
        pass.dispatch_workgroups(width.div_ceil(8), height.div_ceil(8), 1);
    }

    pub(crate) fn encode(&self, pass: &mut wgpu::ComputePass<'_>) {
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(2, &self.work, &[]);
        pass.set_bind_group(3, &self.field, &[]);
        let groups = u32::try_from(self.cells.len())
            .expect("bounded lens cells")
            .div_ceil(COVER);
        // The first row also integrates the exposed part of the bed.
        let width = groups.clamp(BED_COLUMNS, 256);
        pass.dispatch_workgroups(width, groups.div_ceil(width), 1);
    }
}
