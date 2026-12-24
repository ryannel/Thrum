//! A pixel in the Sun's shadow: where it is, and what it looks like with the shadow left out.

use super::*;
use crate::{
    abi::InstanceRecord,
    present::SurfaceProfile,
    runtime::{PicturePart, SubmittedImage, SurfaceOutput},
};

const EXTENT: [u32; 2] = [64, 64];

/// A slab with a small box above it, seen and lit from above.
struct Shade;

impl SceneSource<SourceTick> for Shade {
    fn extract(&self, into: &mut RenderExtractor, page: &SourceTick) -> ExtractReport {
        into.extract(*page, [0.0; 3], |sink| {
            sink.push(0, 1, 1, [0.0, -0.5, 0.0], 0);
            sink.push(1, 1, 2, [0.0, 2.0, 0.0], 0);
        })
    }

    fn frame(
        &self,
        _: SourceTick,
        _: f32,
        _: [u32; 2],
        _: Option<FrameLighting>,
    ) -> Result<SceneFrame, crate::runtime::FrameError> {
        // The box throws its shadow towards -x, clear of itself in this picture.
        Ok(SceneFrame {
            view: SyntheticView::perspective(
                [0.0, 12.0, 0.01],
                [0.0; 3],
                [0.0, 0.0, -1.0],
                1.0,
                1.0,
                0.1,
                100.0,
            )?,
            lighting: FrameLighting::Diagnostic(SyntheticLight {
                direction_to_light: [1.0, 1.0, 0.0],
                irradiance: [4.0; 3],
            }),
        })
    }
}

fn sized(index: u32, half: [f32; 3]) -> InstanceRecord {
    let mut instance = InstanceRecord::identity(index, 0);
    for (axis, extent) in half.into_iter().enumerate() {
        instance.current[axis][axis] = extent;
        instance.normal[axis][axis] = extent.recip();
    }
    instance.previous = instance.current;
    instance
}

fn picture(host: &mut FrameHost<StaticWorld, Shade>, output: &wgpu::Texture) -> SubmittedImage {
    host.enable_depth_capture(1).unwrap();
    let view = output.create_view(&wgpu::TextureViewDescriptor::default());
    let surface = SurfaceOutput {
        view: &view,
        extent: EXTENT,
    };
    assert!(
        host.drive(Duration::ZERO, Some(&surface))
            .unwrap()
            .submitted
    );
    assert!(
        host.leave_out(Some(PicturePart::SunShadows)).is_err(),
        "a part is left out between frames"
    );
    let mut taken = None;
    thrum_test_support::wait::until("the picture and its frame", Duration::from_secs(5), || {
        drop(host.poll_completed().unwrap());
        taken = taken.take().or(host.try_submitted_image().unwrap());
        (taken.is_some() && host.pending_frames() == 0).then_some(())
    });
    host.disable_submitted_capture();
    taken.expect("the picture")
}

#[test]
fn a_shadowed_pixel_is_lit_with_the_shadow_left_out_and_dark_again_after() {
    let Some(test_gpu) = thrum_test_support::gpu(
        "a_shadowed_pixel_is_lit_with_the_shadow_left_out_and_dark_again_after",
        None,
    ) else {
        return;
    };
    pollster::block_on(async {
        let (capabilities, queue) = device::gpu(&test_gpu, 7).await;
        let source = SourceTick {
            epoch: 2,
            tick: 0,
            timeline: 1,
        };
        let mut scene = SyntheticScene::grid(2).unwrap();
        scene.instances = vec![sized(0, [20.0, 0.5, 20.0]), sized(1, [0.5; 3])];
        scene.sun_shadows = true;
        let format = wgpu::TextureFormat::Rgba8Unorm;
        let mut host = Box::pin(FrameHost::new(
            &capabilities,
            &queue,
            FrameConfig {
                render_extent: EXTENT,
                surface: Some(SurfaceProfile {
                    format,
                    extent: EXTENT,
                }),
            },
            StaticWorld {
                authority: source,
                publication: source,
            },
            Shade,
            scene,
            1.0,
        ))
        .await
        .unwrap();
        let output = host.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("leave-out output"),
            size: wgpu::Extent3d {
                width: EXTENT[0],
                height: EXTENT[1],
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
        });

        let whole = picture(&mut host, &output);
        // The box's middle is two metres up, so its shadow is about two metres to -x.
        let depth = whole.depth.as_ref().expect("depth with the picture");
        let shadowed = (0..EXTENT[0])
            .map(|x| [x, EXTENT[1] / 2])
            .find(|&pixel| {
                depth
                    .surface(pixel)
                    .is_some_and(|surface| (surface.world[0] + 2.0).abs() < 0.12)
            })
            .expect("a pixel over the shadow");
        let surface = depth.surface(shadowed).unwrap();
        assert!(surface.world[1].abs() < 0.02, "{surface:?}");
        assert!((surface.distance - 12.17).abs() < 0.1, "{surface:?}");
        let open = [EXTENT[0] - 4, EXTENT[1] / 2];
        let green = |image: &SubmittedImage, pixel| image.light_at(pixel).unwrap()[1];
        assert!(green(&whole, shadowed) < 0.5 * green(&whole, open));

        assert_eq!(host.draws_part(PicturePart::SunShadows), Ok(()));
        host.leave_out(Some(PicturePart::SunShadows)).unwrap();
        let lit = picture(&mut host, &output);
        assert!(green(&lit, shadowed) > 0.9 * green(&lit, open));
        assert!((green(&lit, open) / green(&whole, open) - 1.0).abs() < 0.01);

        // Another part takes its place, and the whole picture comes back exactly.
        host.leave_out(Some(PicturePart::Bloom)).unwrap();
        host.leave_out(None).unwrap();
        assert_eq!(picture(&mut host, &output).rgba, whole.rgba);
        assert!(host.draws_part(PicturePart::Reflections).is_err());
        assert!(
            host.memory()
                .iter()
                .any(|held| held.owner == "targets" && held.bytes() > 0)
        );
    });
}
