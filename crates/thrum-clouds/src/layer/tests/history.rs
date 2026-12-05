use crate::layer::{Uniform, stop_view, temporal};
use bytemuck::Zeroable;
use glam::{Mat4, Vec4};
use thrum_render::runtime::DeviceSite;
use thrum_test_support::readback::{Mip, Readback};
use wgpu::util::DeviceExt;

const SIDE: u32 = 2;
const PIXELS: usize = SIDE as usize * SIDE as usize;

#[test]
fn cloud_history_keeps_uniform_radiance_across_storage_changes() {
    let Some(thrum_test_support::Opened { device, queue, .. }) = thrum_test_support::open(
        "cloud history storage scale",
        None,
        thrum_test_support::Profile::Portable,
        &thrum_test_support::Restriction::default(),
    ) else {
        return;
    };
    let site = DeviceSite::untracked(device.clone());
    let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("cloud history scale witness"),
        source: wgpu::ShaderSource::Wgsl(temporal::SHADER.into()),
    });
    let pipeline = site.compute(&wgpu::ComputePipelineDescriptor {
        label: Some("cloud history scale witness"),
        layout: None,
        module: &shader,
        entry_point: Some("resolve"),
        compilation_options: wgpu::PipelineCompilationOptions::default(),
        cache: None,
    });
    let raster = Mat4::from_cols(Vec4::X, Vec4::Y, Vec4::W - 0.0001 * Vec4::Z, 0.1 * Vec4::Z);
    // View's camera is at the origin and all successive projections are identical.
    let mut view = [0.0_f32; 60];
    for offset in [0, 16, 40] {
        view[offset..offset + 16].copy_from_slice(&raster.to_cols_array());
    }
    let view = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: None,
        contents: bytemuck::cast_slice(&view),
        usage: wgpu::BufferUsages::UNIFORM,
    });
    let depth = device.create_texture(&wgpu::TextureDescriptor {
        label: None,
        size: extent(2 * SIDE, 1),
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Depth32Float,
        usage: wgpu::TextureUsages::TEXTURE_BINDING,
        view_formats: &[],
    });
    let view_group = group(&device, &pipeline, 0, &[view.as_entire_binding()]);
    let depth_view = depth.create_view(&wgpu::TextureViewDescriptor::default());
    let depth_group = group(
        &device,
        &pipeline,
        1,
        &[wgpu::BindingResource::TextureView(&depth_view)],
    );
    let params = buffer(
        &device,
        size_of::<Uniform>() as u64,
        wgpu::BufferUsages::UNIFORM,
    );
    let scale = buffer(&device, temporal::SCALE_BYTES, wgpu::BufferUsages::UNIFORM);
    let scales: [_; 2] = std::array::from_fn(|_| {
        buffer(&device, temporal::SCALE_BYTES, wgpu::BufferUsages::STORAGE)
    });
    let fresh: [_; 2] = std::array::from_fn(|_| transport(&device, wgpu::TextureUsages::COPY_DST));
    let history: [[_; 2]; 2] = std::array::from_fn(|_| {
        std::array::from_fn(|_| {
            transport(
                &device,
                wgpu::TextureUsages::STORAGE_BINDING | wgpu::TextureUsages::COPY_SRC,
            )
        })
    });
    let groups: [_; 2] = std::array::from_fn(|prev| {
        let next = 1 - prev;
        let views = [
            &fresh[0],
            &fresh[1],
            &history[prev][0],
            &history[prev][1],
            &history[next][0],
            &history[next][1],
        ]
        .map(stop_view);
        let resources = std::iter::once(params.as_entire_binding())
            .chain(views.iter().map(wgpu::BindingResource::TextureView))
            .chain([
                scale.as_entire_binding(),
                scales[prev].as_entire_binding(),
                scales[next].as_entire_binding(),
            ])
            .collect::<Vec<_>>();
        group(&device, &pipeline, 2, &resources)
    });
    for sparse_sky in [0, 1] {
        let mut uniform = Uniform::zeroed();
        uniform.render_extent = [2 * SIDE; 2];
        uniform.active_extent = [SIDE; 2];
        uniform.per_pixel_stops = sparse_sky;
        uniform.sparse_stops = sparse_sky;
        uniform.inverse_raster = raster.inverse().to_cols_array_2d();
        uniform.previous_raster = raster.to_cols_array_2d();
        let metadata = [0x3c00, 0x3800, 0, 0];
        for (frame, (storage, red)) in [
            (1.0_f32 / 8192.0, 0x3c00),
            (1.0 / 16384.0, 0x3800),
            (1.0 / 4096.0, 0x4000),
        ]
        .into_iter()
        .enumerate()
        {
            let prev = frame % 2;
            uniform.temporal = if frame == 0 {
                [0, 0, 2, 1]
            } else {
                [1, 0, 2, 0]
            };
            queue.write_buffer(&params, 0, bytemuck::bytes_of(&uniform));
            queue.write_buffer(&scale, 0, bytemuck::bytes_of(&storage));
            // Same physical scattering on the fresh lattice every time, and
            // transmittance stays 0.5. Sparse pixels outside it are carried.
            let rgba = [red, red, red, 0x3800];
            fill(&queue, &fresh[0], rgba);
            let mut fronts = [metadata; PIXELS];
            if sparse_sky != 0 && frame > 0 {
                fronts[1..].fill([0, 0, 0xbc00, 0x3c00]);
                // A margin ray was traced outside the ordinary lattice.
                // Its current sample and age must win over the old texel.
                fronts[1] = metadata;
            }
            write_front(&queue, &fresh[1], fronts);
            let mut encoder =
                device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
            {
                let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor::default());
                pass.set_pipeline(&pipeline);
                pass.set_bind_group(0, &view_group, &[]);
                pass.set_bind_group(1, &depth_group, &[]);
                pass.set_bind_group(2, &groups[prev], &[]);
                pass.dispatch_workgroups(1, 1, 1);
            }
            let result = &history[1 - prev];
            let [colour, age] = result.each_ref().map(|texture| {
                Readback::texture(&device, &mut encoder, texture, Mip::layer(0, 0), ..)
            });
            let submission = queue.submit([encoder.finish()]);
            let expected = [rgba; PIXELS];
            assert_eq!(
                colour.wait(&device, submission.clone()),
                bytemuck::cast_slice::<_, u8>(&expected)
            );
            let age = age.wait(&device, submission);
            let carried = age
                .as_chunks::<8>()
                .0
                .iter()
                .filter(|pixel| {
                    let bits = u16::from_le_bytes([pixel[6], pixel[7]]);
                    if sparse_sky == 0 {
                        bits != 0
                    } else {
                        bits != 0xbc00
                    }
                })
                .count();
            let fresh = if sparse_sky == 0 { 1 } else { 2 };
            assert_eq!(carried, if frame == 0 { 0 } else { PIXELS - fresh });
        }
    }
}

fn write_front(queue: &wgpu::Queue, texture: &wgpu::Texture, pixels: [[u16; 4]; PIXELS]) {
    queue.write_texture(
        texture.as_image_copy(),
        bytemuck::cast_slice(&[pixels; 4]),
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(SIDE * 8),
            rows_per_image: Some(SIDE),
        },
        texture.size(),
    );
}

fn extent(side: u32, layers: u32) -> wgpu::Extent3d {
    wgpu::Extent3d {
        width: side,
        height: side,
        depth_or_array_layers: layers,
    }
}

fn buffer(device: &wgpu::Device, size: u64, usage: wgpu::BufferUsages) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor {
        label: None,
        size,
        usage: usage | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}

fn transport(device: &wgpu::Device, usage: wgpu::TextureUsages) -> wgpu::Texture {
    device.create_texture(&wgpu::TextureDescriptor {
        label: None,
        size: extent(SIDE, 4),
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba16Float,
        usage: usage | wgpu::TextureUsages::TEXTURE_BINDING,
        view_formats: &[],
    })
}

fn fill(queue: &wgpu::Queue, texture: &wgpu::Texture, pixel: [u16; 4]) {
    queue.write_texture(
        texture.as_image_copy(),
        bytemuck::cast_slice(&[pixel; PIXELS * 4]),
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(SIDE * 8),
            rows_per_image: Some(SIDE),
        },
        texture.size(),
    );
}

fn group(
    device: &wgpu::Device,
    pipeline: &wgpu::ComputePipeline,
    index: u32,
    resources: &[wgpu::BindingResource<'_>],
) -> wgpu::BindGroup {
    let entries: Vec<_> = (0..)
        .zip(resources.iter().cloned())
        .map(|(binding, resource)| wgpu::BindGroupEntry { binding, resource })
        .collect();
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: None,
        layout: &pipeline.get_bind_group_layout(index),
        entries: &entries,
    })
}
