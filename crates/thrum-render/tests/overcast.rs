//! A black, grey and twice-as-bright overcast under the same opaque Sun path.
use super::{BINDINGS, probe, world_light_fixture};
use thrum_render::{
    atmosphere::{AtmosphereFrame, GpuSunMapping, SunOpticalDepth},
    synthetic::SyntheticScene,
};
use wgpu::util::DeviceExt as _;

fn cloud(gpu: &thrum_test_support::Opened) -> SunOpticalDepth {
    let mapping = GpuSunMapping {
        region: [-40_000., -40_000., 40_000., 40_000.],
        plane_drift: [40., 0., 0., 1.],
        path_border: [0., 1., 0., 1.],
        far: [0., 0., 1., 0.],
        near: [1500., 3000., 4500., 6000.],
        middle: [0.; 4],
    };
    let params = gpu
        .device
        .create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("overcast profile"),
            contents: bytemuck::bytes_of(&mapping),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::STORAGE,
        });
    let field = gpu.device.create_texture_with_data(
        &gpu.queue,
        &wgpu::TextureDescriptor {
            label: Some("opaque cloud"),
            size: wgpu::Extent3d {
                width: 1,
                height: 1,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba16Float,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::STORAGE_BINDING,
            view_formats: &[],
        },
        wgpu::util::TextureDataOrder::LayerMajor,
        bytemuck::cast_slice(&[half::f16::from_f32(16.).to_bits(); 4]),
    );
    SunOpticalDepth::from_gpu(field, params, 1).expect("profile")
}

pub(super) async fn check(gpu: &thrum_test_support::Opened) {
    type Field = fn(u32, u32, u32, u32) -> [f32; 4];
    let mut scene = SyntheticScene::grid(1).expect("receiver");
    scene.sun_optical_depth = Some(cloud(gpu));
    let frame = AtmosphereFrame::new([0., 1., 0.], 70_000., [1.; 3], 40., 1)
        .expect("overhead Sun")
        .with_view_volume();
    let query = format!(
        "{BINDINGS}
@compute @workgroup_size(1) fn main(@builtin(global_invocation_id) id: vec3<u32>) {{
    let point = atmosphere.camera_altitude.xyz + vec3(0.0,0.0,queries[id.x].x);
    let air = environment_aerial_volume(point,vec2(0.5));
    output[2u*id.x] = vec4(air.scatter,environment_light.sky_diffuse[5].w);
    output[2u*id.x+1u] = vec4(air.transmission,environment_light.sky_diffuse[4].w);
}}"
    );
    let mut runs = Vec::new();
    let decks: [(f32, Field); 3] = [
        (0., |_, _, _, _| [0.; 4]),
        (2048., |_, _, _, _| [2048., 2048., 2048., 0.]),
        (4096., |_, _, _, _| [4096., 4096., 4096., 0.]),
    ];
    for (level, field) in decks {
        let (mut host, products) =
            world_light_fixture::prepare_scene(gpu, frame, Some(field), None, scene.clone()).await;
        host.capture_pixels().expect("submit profile");
        let env = products
            .lock()
            .expect("observer")
            .take()
            .expect("sky products");
        let air = probe(
            &gpu.device,
            &gpu.queue,
            &env,
            &[
                [500., 0., 0., 0.],
                [8_000., 0., 0., 0.],
                [24_000., 0., 0., 0.],
            ],
            &query,
            2,
        );
        for pair in air.as_chunks::<2>().0 {
            assert!((pair[0][3] - level).abs() < 0.01, "mean luminance {pair:?}");
            assert!((pair[1][3] - 1.).abs() < 1e-5, "full cover {pair:?}");
        }
        runs.push(air);
    }
    for i in [0, 2, 4] {
        let [black, grey, bright] = [&runs[0], &runs[1], &runs[2]];
        assert_eq!(black[i + 1], grey[i + 1], "fixed extinction");
        assert_eq!(grey[i + 1], bright[i + 1], "fixed extinction");
        for c in 0..3 {
            let one = grey[i][c] - black[i][c];
            let two = bright[i][c] - black[i][c];
            assert!(
                one > 0. && (two / one - 2.).abs() < 0.01,
                "linear air light {i} {c} {one} {two}"
            );
        }
    }
}
