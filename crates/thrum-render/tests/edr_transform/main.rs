//! Guard the shared tone function at the Apple drawable's actual precision.
mod display_attachment;
mod edr_sun;
mod sdr_sun;

use half::f16;
use thrum_test_support::{Profile, Restriction, gpu};

const KNEE: f64 = 0.76;
const HEADROOM: [f32; 6] = [1.0, 1.5, 2.0, 4.0, 8.0, 16.0];
const CHROMA: [[f32; 3]; 4] = [
    [1.0, 1.0, 1.0],
    [1.0, 0.2, 0.0],
    [0.0, 1.0, 0.3],
    [0.4, 0.0, 1.0],
];

fn reference(rgb: [f64; 3], headroom: f64) -> [f64; 3] {
    let x = rgb.into_iter().fold(0.0, f64::max);
    if x <= KNEE {
        return rgb;
    }
    let stops = x.log2();
    let ramp = |start: f64, width: f64| {
        let t = ((stops - start) / width).clamp(0.0_f64, 1.0);
        t * t * (3.0 - 2.0 * t)
    };
    let progress = 0.60 * ramp(0.0, 2.6) + 0.40 * ramp(5.0, 18.0);
    let lift = (headroom - 1.0) * progress;
    let colour = 0.85 * (1.0 - progress);
    let sdr = sdr_reference(rgb, headroom);
    std::array::from_fn(|i| sdr[i] + lift * (1.0 - colour * (1.0 - rgb[i] / x)))
}

fn sdr_reference(rgb: [f64; 3], headroom: f64) -> [f64; 3] {
    let x = rgb.into_iter().fold(0.0, f64::max);
    if x <= KNEE {
        return rgb;
    }
    let legacy_peak = 1.0 - 0.24 * 0.24 / (x - 0.52);
    let g = 1.0 / (0.15 * (x - legacy_peak) + 1.0);
    let t = ((x.log2() - 16.68) / 0.54).clamp(0.0, 1.0);
    let detailed_peak = 0.90 - 0.14 * 0.14 / (x - 0.62) + 0.10 * t * t * (3.0 - 2.0 * t);
    let h = (headroom - 1.0).clamp(0.0, 1.0);
    let blend = h * h * (3.0 - 2.0 * h);
    let peak = detailed_peak * (1.0 - blend) + legacy_peak * blend;
    rgb.map(|channel| (1.0 - g) * peak + channel / x * peak * g)
}

fn peaks() -> Vec<f32> {
    let mut values = vec![0.0, 0.759, 0.76, 0.761, 0.999, 1.001, 31.999, 32.001];
    values.extend((-128_i16..=384).map(|step| (f32::from(step) / 16.0).exp2()));
    let exposure = sdr_sun::EXPOSURE[..2]
        .iter()
        .map(|&word| f32::from_bits(word))
        .product::<f32>();
    values.extend(sdr_sun::TEXELS.map(|(_, _, rgb)| f16::from_bits(rgb[0]).to_f32() / exposure));
    values.sort_by(f32::total_cmp);
    values
}

// RGB as loaded, followed by H and the two uncombined C07 words. The shader
// multiplies them in f32 just as the present pass does. A set final word
// selects the SDR branch on the H=1 control rows.
type Sample = [[f32; 4]; 2];

fn sample([r, g, b]: [f32; 3], headroom: f32, exposure: [f32; 2]) -> Sample {
    [[r, g, b, headroom], [exposure[0], exposure[1], 0.0, 0.0]]
}

fn samples() -> Vec<Sample> {
    let peaks = peaks();
    HEADROOM
        .into_iter()
        .flat_map(|headroom| {
            CHROMA.into_iter().flat_map({
                let peaks = &peaks;
                move |chroma| {
                    peaks
                        .iter()
                        .map(move |x| sample(chroma.map(|channel| x * channel), headroom, [1.0; 2]))
                }
            })
        })
        .collect()
}

#[test]
fn cpu_reference_has_the_sdr_identity_and_matches_knee_slopes() {
    let step = 1e-7;
    for headroom in HEADROOM.map(f64::from) {
        for chroma in CHROMA.map(|rgb| rgb.map(f64::from)) {
            let close = |x| reference(chroma.map(|c| c * x), headroom);
            let below = close(KNEE - step);
            let at = close(KNEE);
            let above = close(KNEE + step);
            for channel in 0..3 {
                assert!((at[channel] - chroma[channel] * KNEE).abs() < 1e-15);
                let left = (at[channel] - below[channel]) / step;
                let right = (above[channel] - at[channel]) / step;
                assert!(
                    (left - right).abs() < 5e-6,
                    "H={headroom} channel={channel}"
                );
            }
        }
    }
    for [[r, g, b, h], _] in samples() {
        let rgb = [r, g, b].map(f64::from);
        let mapped = reference(rgb, f64::from(h));
        assert!(
            mapped
                .into_iter()
                .all(|v| (0.0..=f64::from(h)).contains(&v))
        );
        if h.to_bits() == 1.0_f32.to_bits() {
            for (a, b) in mapped.into_iter().zip(sdr_reference(rgb, 1.0)) {
                assert!((a - b).abs() <= f64::EPSILON);
            }
        }
    }
}

#[test]
fn metal_half_attachment_preserves_the_measured_sun_and_is_monotone() {
    let Some(gpu) = gpu("EDR transform", Some(wgpu::Backend::Metal)) else {
        return;
    };
    let (device, queue) = gpu.device(Profile::Portable, &Restriction::default());
    let width = u32::try_from(peaks().len()).unwrap();
    let mut samples = samples();
    let sweep_len = samples.len();
    let exposure = edr_sun::EXPOSURE.map(f32::from_bits);
    samples.extend(
        edr_sun::TEXELS.map(|(_, _, rgb)| {
            sample(rgb.map(|word| f16::from_bits(word).to_f32()), 2.0, exposure)
        }),
    );
    samples.resize(sweep_len + width as usize, sample([0.0; 3], 2.0, exposure));
    let sdr_start = samples.len();
    let sdr_len = width as usize * CHROMA.len();
    samples.extend_from_within(..sdr_len);
    for sample in &mut samples[sdr_start..] {
        sample[1][3] = 1.0;
    }
    let height = u32::try_from(samples.len()).unwrap() / width;
    let output = read_float_target(&device, &queue, &samples, width, height);
    for (inputs, colours) in samples[..sweep_len]
        .chunks_exact(width as usize)
        .zip(output.chunks_exact(width as usize))
    {
        let mut prior = [0.0; 3];
        for (&[[r, g, b, h], _], &[red, green, blue, _]) in inputs.iter().zip(colours) {
            let rgb = [r, g, b];
            let expected = reference(rgb.map(f64::from), f64::from(h));
            let actual = [red, green, blue];
            for channel in 0..3 {
                let value = actual[channel];
                assert!((0.0..=h).contains(&value), "{rgb:?} H={h}: {actual:?}");
                assert_half_matches(value, expected[channel], rgb, h);
                assert!(
                    value >= prior[channel],
                    "{rgb:?} H={h}: {actual:?} after {prior:?}"
                );
            }
            prior = actual;
        }
    }
    for (edr, sdr) in output[..sdr_len].iter().zip(&output[sdr_start..]) {
        assert_eq!(edr.map(f32::to_bits), sdr.map(f32::to_bits));
    }
    let mut gradient = Vec::new();
    let mut interior = Vec::new();
    for (i, &(x, y, _)) in edr_sun::TEXELS.iter().enumerate() {
        let [[r, g, b, h], _] = samples[sweep_len + i];
        let rgb = [r, g, b];
        let exposed = rgb.map(|v| f64::from(v) / f64::from(exposure[0] * exposure[1]));
        let expected = reference(exposed, f64::from(h));
        let [red, green, blue, _] = output[sweep_len + i];
        for (value, expected) in [red, green, blue].into_iter().zip(expected) {
            assert_half_matches(value, expected, rgb, h);
        }
        let input_peak = rgb.into_iter().fold(0.0, f32::max);
        let output_peak = red.max(green).max(blue);
        assert!(output_peak > 1.0 && output_peak <= h, "Sun at ({x}, {y})");
        gradient.push((input_peak, output_peak));
        if edr_sun::INTERIOR & (1 << i) != 0 {
            interior.push(output_peak);
        }
    }
    gradient.sort_by(|a, b| a.0.total_cmp(&b.0));
    assert!(gradient.windows(2).all(|pair| pair[0].1 <= pair[1].1));
    assert!(gradient.first().unwrap().1 < gradient.last().unwrap().1);
    // Also guard the bright interior: an unclipped edge alone can hide a plateau.
    interior.sort_by(f32::total_cmp);
    assert!(interior.first().unwrap() < interior.last().unwrap());
}

#[test]
fn metal_undithered_sdr_attachment_keeps_ordered_core_codes() {
    let Some(gpu) = gpu("SDR highlight detail", Some(wgpu::Backend::Metal)) else {
        return;
    };
    let (device, queue) = gpu.device(Profile::Portable, &Restriction::default());
    let attachment = display_attachment::DisplayAttachment::new(&device, &queue);
    let texels = sdr_sun::TEXELS.map(|(_, _, rgb)| rgb);
    let words = sdr_sun::EXPOSURE;
    let sdr = attachment.draw(&texels, words, None);
    let h1 = attachment.draw(&texels, words, Some(1.0));
    let scale = f64::from(f32::from_bits(words[0]) * f32::from_bits(words[1]));
    let mut ordered = Vec::new();
    let mut interior = Vec::new();
    for (i, &(x, y, input)) in sdr_sun::TEXELS.iter().enumerate() {
        let rgba = &sdr[i * 4..][..4];
        let float = &bytemuck::cast_slice::<_, [u16; 4]>(&h1)[i];
        let exposed = input.map(|v| f64::from(f16::from_bits(v).to_f32()) / scale);
        let expected = reference(exposed, 1.0).map(srgb_code);
        for channel in 0..3 {
            assert_eq!(
                rgba[channel], expected[channel],
                "({x},{y}) channel {channel}"
            );
            let h1_code = srgb_code(f64::from(f16::from_bits(float[channel]).to_f32()));
            assert!(
                rgba[channel].abs_diff(h1_code) <= 1,
                "({x},{y}) channel {channel}"
            );
        }
        assert_eq!(rgba[3], 255);
        let peak = *rgba[..3].iter().max().unwrap();
        ordered.push((input[0], peak));
        if (733..=736).contains(&x) && (263..=266).contains(&y) {
            interior.push(peak);
        }
    }
    ordered.sort_by_key(|pair| pair.0);
    assert!(ordered.windows(2).all(|p| p[0].1 <= p[1].1), "{ordered:?}");
    ordered.dedup_by_key(|pair| pair.1);
    assert!(ordered.len() >= 3, "{ordered:?}");
    assert!(
        interior.iter().min() < interior.iter().max(),
        "{interior:?}"
    );

    // Verify that the actual float entry point still stores the reviewed
    // post-MetalFX H=2 samples, not only the standalone sweep's expression.
    let texels = edr_sun::TEXELS.map(|(_, _, rgb)| rgb);
    let [a, b] = edr_sun::EXPOSURE;
    let h2 = attachment.draw(&texels, [a, b, 0, 0, 0, 0, 0, 1], Some(2.0));
    for (input, output) in texels
        .into_iter()
        .zip(bytemuck::cast_slice::<_, [u16; 4]>(&h2))
    {
        let input = input.map(|v| f16::from_bits(v).to_f32());
        let exposure = f64::from(f32::from_bits(a) * f32::from_bits(b));
        let expected = reference(input.map(|v| f64::from(v) / exposure), 2.0);
        for channel in 0..3 {
            let actual = f16::from_bits(output[channel]).to_f32();
            assert_half_matches(actual, expected[channel], input, 2.0);
        }
    }
    check_standard_response(&attachment);
}

/// The standard response through both production entry points: a grey ramp never turns, middle
/// grey and a sunlit white land on their codes, headroom moves the shoulder and nothing below
/// it, and saturated light stays in range.
fn check_standard_response(attachment: &display_attachment::DisplayAttachment<'_>) {
    const GREY: f64 = 0.119_366_207;
    const STANDARD: u32 = 3;
    let stops: Vec<f64> = (-96..=160).map(|step| f64::from(step) / 8.0).collect();
    // The meter's gain keeps the ramp inside binary16.
    let gain = 2.0_f32.powi(-7);
    let texels = |chroma: [f64; 3]| -> Vec<[u16; 3]> {
        stops
            .iter()
            .map(|stop| {
                chroma.map(|c| f16::from_f64(c * GREY * stop.exp2() * f64::from(gain)).to_bits())
            })
            .collect()
    };
    let words = [gain.to_bits(), 1.0_f32.to_bits(), 0, 0, 0, 0, 0, STANDARD];
    let grey = texels([1.0; 3]);
    let codes = attachment.draw(&grey, words, None);
    let codes: Vec<u8> = codes
        .as_chunks::<4>()
        .0
        .iter()
        .map(|pixel| pixel[0])
        .collect();
    assert!(codes.is_sorted(), "{codes:?}");
    let code_at = |stop: f64| {
        let index = stops
            .iter()
            .position(|&at| at >= stop)
            .expect("inside the ramp");
        codes[index]
    };
    assert!(code_at(0.0).abs_diff(118) <= 1, "grey {}", code_at(0.0));
    let white = attachment.draw(
        &[[f16::from_f64(0.8 / 0.18 * GREY * f64::from(gain)).to_bits(); 3]],
        words,
        None,
    )[0];
    assert!((230..=238).contains(&white), "sunlit white {white}");
    assert!(code_at(6.0) < code_at(12.0) && code_at(12.0) < code_at(18.0));

    let float = |texels: &[[u16; 3]], headroom: f32| -> Vec<[f32; 3]> {
        bytemuck::cast_slice::<_, [u16; 4]>(&attachment.draw(texels, words, Some(headroom)))
            .iter()
            .map(|&[r, g, b, _]| [r, g, b].map(|word| f16::from_bits(word).to_f32()))
            .collect()
    };
    let unity = float(&grey, 1.0);
    for headroom in HEADROOM {
        let ramp = float(&grey, headroom);
        assert!(ramp.is_sorted_by(|a, b| a[0] <= b[0]), "H={headroom}");
        assert!(ramp[ramp.len() - 1][0] > 0.98 * headroom);
        for ((at, value), unity) in stops.iter().zip(&ramp).zip(&unity) {
            assert!(value[0] <= headroom);
            if *at <= 1.4 {
                assert_eq!(value, unity, "H={headroom} moves {at} stops");
            }
        }
    }
    for (value, &code) in unity.iter().zip(&codes) {
        assert!(srgb_code(f64::from(value[0])).abs_diff(code) <= 1);
    }
    for chroma in &CHROMA[1..] {
        for headroom in [1.0, 4.0] {
            for value in float(&texels(chroma.map(f64::from)), headroom) {
                assert!(
                    value
                        .iter()
                        .all(|channel| (0.0..=headroom).contains(channel)),
                    "{chroma:?} H={headroom}: {value:?}"
                );
            }
        }
    }
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "The clamped transfer rounds to a single 8-bit sRGB code"
)]
fn srgb_code(linear: f64) -> u8 {
    let linear = linear.clamp(0.0, 1.0);
    let encoded = if linear <= 0.003_130_8 {
        12.92 * linear
    } else {
        1.055 * linear.powf(1.0 / 2.4) - 0.055
    };
    (encoded * 255.0).round() as u8
}

fn assert_half_matches(value: f32, expected: f64, rgb: [f32; 3], headroom: f32) {
    let actual = f16::from_f32(value).to_bits();
    let nearest = f16::from_f64(expected).to_bits();
    // Metal attachment conversion can land one binary16 code below round-to-nearest.
    assert!(
        actual.abs_diff(nearest) <= 1,
        "{rgb:?} H={headroom}: {value} differs from {expected}"
    );
}

fn read_float_target(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    samples: &[Sample],
    width: u32,
    height: u32,
) -> Vec<[f32; 4]> {
    use wgpu::util::DeviceExt as _;

    let source = format!(
        "{}\nconst WIDTH: u32 = {width}u;\n{}",
        include_str!("../../src/synthetic/display/neutral_highlights.wgsl"),
        r"
struct Sample {
    colour_and_headroom: vec4<f32>,
    exposure: vec4<f32>,
}
@group(0) @binding(0) var<storage, read> samples: array<Sample>;
@vertex fn vertex(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
    return vec4(array(vec2(-1.0, -1.0), vec2(3.0, -1.0), vec2(-1.0, 3.0))[i], 0.0, 1.0);
}
@fragment fn fragment(@builtin(position) p: vec4<f32>) -> @location(0) vec4<f32> {
    let sample = samples[u32(p.y) * WIDTH + u32(p.x)];
    let c = sample.colour_and_headroom;
    return vec4(neutral_highlights(c.xyz, sample.exposure.x * sample.exposure.y,
        c.w, sample.exposure.w == 0.0), 1.0);
}
"
    );
    let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("EDR curve samples"),
        source: wgpu::ShaderSource::Wgsl(source.into()),
    });
    let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("EDR half float comparison"),
        layout: None,
        vertex: wgpu::VertexState {
            module: &shader,
            entry_point: Some("vertex"),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            buffers: &[],
        },
        primitive: wgpu::PrimitiveState::default(),
        depth_stencil: None,
        multisample: wgpu::MultisampleState::default(),
        fragment: Some(wgpu::FragmentState {
            module: &shader,
            entry_point: Some("fragment"),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            targets: &[Some(wgpu::TextureFormat::Rgba16Float.into())],
        }),
        multiview_mask: None,
        cache: None,
    });
    let input = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("Independent EDR samples"),
        contents: bytemuck::cast_slice(samples),
        usage: wgpu::BufferUsages::STORAGE,
    });
    let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: None,
        layout: &pipeline.get_bind_group_layout(0),
        entries: &[wgpu::BindGroupEntry {
            binding: 0,
            resource: input.as_entire_binding(),
        }],
    });
    let extent = wgpu::Extent3d {
        width,
        height,
        depth_or_array_layers: 1,
    };
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("EDR output at drawable precision"),
        size: extent,
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba16Float,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    });
    let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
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
        pass.set_bind_group(0, &group, &[]);
        pass.draw(0..3, 0..1);
    }
    let readback = thrum_test_support::readback::Readback::texture(
        device,
        &mut encoder,
        &texture,
        thrum_test_support::readback::Mip::level(0),
        ..,
    );
    let submission = queue.submit([encoder.finish()]);
    let bytes = readback.wait(device, submission);
    bytemuck::cast_slice::<_, [u16; 4]>(&bytes)
        .iter()
        .map(|rgba| rgba.map(|word| f16::from_bits(word).to_f32()))
        .collect()
}
