//! Draw the production display entry points, with the WP24 selection enabled.
use thrum_test_support::readback::{Mip, Readback};
use wgpu::util::DeviceExt as _;

const SDR_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;
const FLOAT_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;

pub(super) struct DisplayAttachment<'a> {
    device: &'a wgpu::Device,
    queue: &'a wgpu::Queue,
    shader: wgpu::ShaderModule,
}

impl<'a> DisplayAttachment<'a> {
    pub(super) fn new(device: &'a wgpu::Device, queue: &'a wgpu::Queue) -> Self {
        let (_, source) = thrum_render::composed_sources()
            .into_iter()
            .find(|(name, _)| *name == "Display")
            .expect("composed present shader");
        let source = source.replace(
            "const SDR_HIGHLIGHT_DETAIL: bool = false;",
            "const SDR_HIGHLIGHT_DETAIL: bool = true;",
        );
        assert!(source.contains("const SDR_HIGHLIGHT_DETAIL: bool = true;"));
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("selected display transform"),
            source: wgpu::ShaderSource::Wgsl(source.into()),
        });
        Self {
            device,
            queue,
            shader,
        }
    }

    pub(super) fn draw(
        &self,
        rgb: &[[u16; 3]],
        mut words: [u32; 8],
        headroom: Option<f32>,
    ) -> Vec<u8> {
        let Self {
            device,
            queue,
            shader,
        } = self;
        // Set the production undithered overlay for SDR only. Do not alter the
        // sampled exposure or select a diagnostic that bypasses the shoulder.
        if headroom.is_none() {
            words[7] |= 5 << 8;
        }
        let texels: Vec<[u16; 4]> = rgb.iter().map(|&[r, g, b]| [r, g, b, 0x3c00]).collect();
        let size = wgpu::Extent3d {
            width: u32::try_from(texels.len()).expect("fixture row fits a texture width"),
            height: 1,
            depth_or_array_layers: 1,
        };
        let scene = device.create_texture_with_data(
            queue,
            &texture(
                "retained scene colour",
                size,
                FLOAT_FORMAT,
                wgpu::TextureUsages::TEXTURE_BINDING,
            ),
            wgpu::util::TextureDataOrder::LayerMajor,
            bytemuck::cast_slice(&texels),
        );
        let exposure = uniform(device, "resolved exposure", bytemuck::bytes_of(&words));
        let scene_view = scene.create_view(&wgpu::TextureViewDescriptor::default());
        let format = if headroom.is_some() {
            FLOAT_FORMAT
        } else {
            SDR_FORMAT
        };
        let pipeline = pipeline(device, shader, format, headroom.is_some());
        let scene_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &pipeline.get_bind_group_layout(0),
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&scene_view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: exposure.as_entire_binding(),
                },
                // Production overlays require a motion binding. Undithered and
                // ordinary float output do not sample it.
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::TextureView(&scene_view),
                },
            ],
        });
        let edr_group = headroom.map(|h| {
            let buffer = uniform(
                device,
                "drawable headroom",
                bytemuck::bytes_of(&[h, h, 0.0, 0.0]),
            );
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: None,
                layout: &pipeline.get_bind_group_layout(1),
                entries: &[wgpu::BindGroupEntry {
                    binding: 0,
                    resource: buffer.as_entire_binding(),
                }],
            })
        });
        let target = device.create_texture(&texture(
            "display output at attachment precision",
            size,
            format,
            wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        ));
        let view = target.create_view(&wgpu::TextureViewDescriptor::default());
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                ..Default::default()
            });
            pass.set_pipeline(&pipeline);
            pass.set_bind_group(0, &scene_group, &[]);
            if let Some(group) = &edr_group {
                pass.set_bind_group(1, group, &[]);
            }
            pass.draw(0..3, 0..1);
        }
        let readback = Readback::texture(device, &mut encoder, &target, Mip::level(0), ..);
        let submission = queue.submit([encoder.finish()]);
        readback.wait(device, submission)
    }
}

fn uniform(device: &wgpu::Device, label: &'static str, contents: &[u8]) -> wgpu::Buffer {
    device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some(label),
        contents,
        usage: wgpu::BufferUsages::UNIFORM,
    })
}

fn texture(
    label: &'static str,
    size: wgpu::Extent3d,
    format: wgpu::TextureFormat,
    usage: wgpu::TextureUsages,
) -> wgpu::TextureDescriptor<'static> {
    wgpu::TextureDescriptor {
        label: Some(label),
        size,
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage,
        view_formats: &[],
    }
}

fn pipeline(
    device: &wgpu::Device,
    shader: &wgpu::ShaderModule,
    format: wgpu::TextureFormat,
    edr: bool,
) -> wgpu::RenderPipeline {
    let (vertex, fragment) = if edr {
        ("edr_vertex", "edr_fragment")
    } else {
        ("vertex", "fragment")
    };
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: None,
        layout: None,
        vertex: wgpu::VertexState {
            module: shader,
            entry_point: Some(vertex),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            buffers: &[],
        },
        primitive: wgpu::PrimitiveState::default(),
        depth_stencil: None,
        multisample: wgpu::MultisampleState::default(),
        fragment: Some(wgpu::FragmentState {
            module: shader,
            entry_point: Some(fragment),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            targets: &[Some(format.into())],
        }),
        multiview_mask: None,
        cache: None,
    })
}
