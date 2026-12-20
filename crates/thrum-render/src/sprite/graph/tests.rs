use std::time::Duration;

use super::{CaptureSource, EffectTime, PreparedSprites, SpriteTarget};
use crate::sprite::{EmbeddedSheet, SpriteFrame, SpriteRect, SpriteRow, SpriteScene, SpriteView};

#[test]
fn two_sprite_passes_record_independent_targets_in_one_submission() {
    let mut descriptor = wgpu::InstanceDescriptor::new_without_display_handle();
    descriptor.backends = wgpu::Backends::METAL;
    let instance = wgpu::Instance::new(descriptor);
    let Some(gpu) = thrum_test_support::gpu_on("independent sprite passes", &instance) else {
        return;
    };
    let crate::capabilities::OpenedDevice {
        device,
        queue,
        capabilities,
        ..
    } = pollster::block_on(
        crate::capabilities::DeviceRecipe::default().open_admitted(&instance, &gpu.adapter),
    )
    .expect("open the admitted Metal sprite device");
    let colors = [[240, 60, 72, 255], [46, 208, 141, 255]];
    let scene = SpriteScene::new(
        EmbeddedSheet {
            extent: [2, 1],
            rgba: colors.concat().into(),
            frames: [0, 1]
                .map(|x| SpriteRect {
                    origin: [x, 0],
                    size: [1; 2],
                })
                .into(),
            texels_per_unit: 1.0,
        },
        1,
    );
    verify_shader_uploads(&capabilities, &queue, scene.clone());
    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    let mut reads = Vec::new();
    let time = EffectTime {
        epoch: 1,
        timeline: 0,
        tick: 1,
        tick_duration: Duration::from_millis(16),
        alpha: 1.0,
        display_phase: 1.0,
        capture: true,
    };
    for (index, extent) in [[16, 12], [12, 16]].into_iter().enumerate() {
        let mut prepared = pollster::block_on(PreparedSprites::prepare(
            &capabilities,
            &queue,
            scene.clone(),
        ))
        .expect("prepared independent sprite pass");
        let mut target = SpriteTarget::prepare(&prepared, extent, CaptureSource::Sdr, None)
            .expect("independent sprite destination");
        let centre = [f64::from(u32::try_from(index).unwrap()) * 4.0, 0.0];
        let frame = SpriteFrame {
            view: SpriteView {
                centre,
                pixels_per_unit: 2.0,
            },
            rows: &[SpriteRow::new(u32::try_from(index).unwrap(), centre)],
        };
        let mut upload = prepared
            .upload(&queue, &mut target, frame.into(), 1.0, false)
            .expect("own view and rows");
        let mut pixels = target.readback(&device);
        prepared
            .record(
                &mut encoder,
                &target,
                None,
                Some(&mut pixels),
                None,
                Some(&mut upload.stats),
                time,
                None,
            )
            .expect("record sprite invocation and its readback");
        assert_eq!(upload.stats.draws, 1);
        reads.push((extent, pixels));
    }
    let submission = queue.submit([encoder.finish()]);
    device
        .poll(wgpu::PollType::Wait {
            submission_index: Some(submission),
            timeout: Some(Duration::from_secs(10)),
        })
        .expect("both sprite passes retire");
    for (([width, height], mut pixels), color) in reads.into_iter().zip(colors) {
        let rgba = pixels
            .try_collect(capabilities.generation())
            .expect("valid pixels")
            .expect("completed pixels");
        let centre = ((height / 2) * width + width / 2) as usize * 4;
        assert_eq!(&rgba[centre..centre + 4], &color);
        assert_eq!(&rgba[..4], &[0, 0, 0, 255]);
    }
}

fn verify_shader_uploads(
    caps: &crate::capabilities::DeviceCapabilities,
    queue: &wgpu::Queue,
    mut scene: SpriteScene,
) {
    use crate::sprite::{SpritePictureShader, SpriteShader, SpriteShaderValue};
    let prepare = |scene| pollster::block_on(PreparedSprites::prepare(caps, queue, scene)).unwrap();
    assert!(prepare(scene.clone()).sprites.hooks.is_none());
    let shader = |prefix: &str, gain: &str| {
        SpriteShader::new(
            "values",
            &format!(
                "{prefix} fn shade_sprite(s:SpriteSample)->vec4f {{return s.color * {gain};}}"
            ),
        )
        .unwrap()
    };
    let inputs = "struct Inputs { level:f32 }";
    scene.set_shaders(vec![
        shader("", "1.0"),
        shader("", "thrum.scene_time"),
        shader(inputs, "inputs.level"),
        shader(inputs, "inputs.level * thrum.time"),
    ]);
    let mut prepared = prepare(scene.clone());
    let pass = &mut prepared.sprites;
    let hooks = pass.hooks.as_mut().unwrap();
    let mut upload = |slot, time, scene_time, level| {
        hooks.select(slot, &mut pass.pipeline);
        assert_eq!(hooks.value_group().is_some(), matches!(slot, Some(1..)));
        hooks.upload(
            queue,
            SpritePictureShader {
                time,
                scene_time,
                inputs: &[SpriteShaderValue {
                    name: "level",
                    components: 1,
                    value: [level, 0.0, 0.0, 0.0],
                }],
            },
            &scene,
        )
    };
    assert_eq!(upload(None, 1.0, 1.0, 0.5), 0);
    assert_eq!(upload(Some(0), 2.0, 2.0, 0.5), 0);
    assert_eq!(upload(Some(1), 3.0, 3.0, 0.5), 16);
    assert_eq!(upload(Some(1), 4.0, 3.0, 1.0), 0);
    assert_eq!(upload(Some(2), 5.0, 4.0, 0.5), 256);
    assert_eq!(upload(Some(2), 6.0, 5.0, 0.5), 0);
    assert_eq!(upload(Some(3), 7.0, 6.0, 0.5), 272);
    assert_eq!(upload(Some(3), 8.0, 7.0, 0.5), 16);
    assert_eq!(upload(None, 9.0, 8.0, 1.0), 0);
    assert_eq!(upload(Some(2), 10.0, 9.0, 1.0), 256);
}
