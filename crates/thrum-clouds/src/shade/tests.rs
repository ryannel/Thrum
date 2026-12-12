//! Focused lighting diagnosis on a real Metal scene contribution.
mod fixture;
use super::*;
use std::{path::Path, time::Duration};
use thrum_render::contribution::EffectTime;

/// Whether each submitted recording walked formations, and its view word.
type ReaderRecords = Arc<Mutex<Vec<(bool, u32)>>>;

struct Observed {
    probe: Option<crate::layer::diagnostic::Probe>,
    shade: Shade,
    output: Arc<Mutex<Option<Vec<wgpu::Texture>>>>,
    buffers: Arc<Mutex<Option<Vec<wgpu::Buffer>>>>,
    /// When present, selects the formation walk through the quality knob at
    /// preparation and records what each submitted recording read.
    reader: Option<ReaderRecords>,
    /// When present, selects the local light taps through the quality knob at
    /// preparation and records the selection word each recording wrote.
    local_light: Option<(u32, Arc<Mutex<Vec<u32>>>)>,
}

impl SceneContribution for Observed {
    fn passes(&self) -> ContributionPasses {
        self.shade.passes()
    }
    fn rebuild(&mut self, surface: &SceneSurface<'_>) -> Result<(), FrameError> {
        self.shade.rebuild(surface)?;
        if self.reader.is_some() {
            self.shade
                .set_quality_knob(quality::READER, 1)
                .expect("reader knob");
            self.shade.commit_quality_knobs();
        }
        if let Some((value, _)) = &self.local_light {
            self.shade
                .set_quality_knob(quality::LOCAL_LIGHT, *value)
                .expect("local light knob");
            self.shade.commit_quality_knobs();
        }
        let gpu = self.shade.gpu.as_mut().expect("prepared clouds");
        let sky = gpu.sky.as_mut().expect("visible clouds");
        let probe = crate::layer::diagnostic::Probe::new(sky, surface.device);
        *self.buffers.lock().expect("buffers") =
            Some(vec![probe.output.clone(), sky.products(0).hemisphere_light]);
        let mut textures = gpu.weather.textures()[..2].to_vec();
        textures.push(sky.products(0).fresh_transport);
        *self.output.lock().expect("textures") = Some(textures);
        self.probe = Some(probe);
        Ok(())
    }
    fn effect_graph(&self) -> EffectGraph {
        self.shade.effect_graph()
    }
    fn effect_runs(&self, index: usize, frame: &ContributionFrame) -> bool {
        self.shade.effect_runs(index, frame)
    }
    fn encode_effect(
        &mut self,
        index: usize,
        pass: &mut wgpu::ComputePass<'_>,
        frame: &ContributionFrame,
    ) {
        self.shade.encode_effect(index, pass, frame);
    }
    fn encode_upload(&mut self, encoder: &mut wgpu::CommandEncoder, frame: &ContributionFrame) {
        self.shade.encode_upload(encoder, frame);
    }
    fn encode_after_opaque(
        &mut self,
        index: usize,
        pass: &mut wgpu::ComputePass<'_>,
        frame: &ContributionFrame,
    ) {
        self.shade.encode_after_opaque(index, pass, frame);
        if index == 1 {
            self.probe.as_ref().expect("prepared observer").encode(pass);
        }
    }
    fn after_opaque_runs(&self, index: usize, frame: &ContributionFrame) -> bool {
        self.shade.after_opaque_runs(index, frame)
    }
    fn draw_after_opaque(
        &self,
        index: usize,
        pass: &mut wgpu::RenderPass<'_>,
        frame: &ContributionFrame,
    ) {
        self.shade.draw_after_opaque(index, pass, frame);
    }
    fn submitted(&mut self, history: bool) {
        if let Some(reader) = &self.reader {
            let volume = &self
                .shade
                .gpu
                .as_ref()
                .expect("prepared clouds")
                .weather
                .volume;
            reader
                .lock()
                .expect("reader")
                .push((volume.walks_formations(), volume.reader_word()));
        }
        if let Some((_, words)) = &self.local_light {
            let sky = self
                .shade
                .gpu
                .as_ref()
                .and_then(|gpu| gpu.sky.as_ref())
                .expect("visible clouds");
            words.lock().expect("local light").push(sky.light_word());
        }
        self.shade.submitted(history);
    }
}

fn config() -> ShadeConfig {
    ShadeConfig {
        seed: 39,
        model: Profile {
            pitch: 3000.0,
            puff_fade: 100.0,
            puff_erosion: 0.85,
            period: 1800.0,
            detail_mean: 0.5,
            erosion: 0.7,
        },
        types: vec![
            Type {
                base: 1600.0,
                depth: [300.0, 600.0],
                liquid_water: 0.00025,
                droplet_radius: 0.00001,
                deck: 1.0,
                profile: [0.2, 0.2],
            },
            Type {
                base: 1600.0,
                depth: [1100.0, 3000.0],
                liquid_water: 0.0004,
                droplet_radius: 0.000_012,
                deck: 0.0,
                profile: [0.08, 0.45],
            },
        ],
        volume: WeatherVolumeProfile {
            size: 12,
            voxels: vec![50.0, 100.0],
            parts: [2, 1],
            key_interval: 2,
            coarse: Vec::new(),
            coarse_slots: 0,
        },
        weather: WeatherProfile {
            size: 256,
            texels: vec![20.0, 80.0, 320.0, 3200.0],
            maximum_age: 0.5,
        },
        sun: SunProfile {
            size: 256,
            levels: [80.0, 320.0, 1600.0]
                .into_iter()
                .zip([48, 32, 16])
                .map(|(texel, slices)| crate::SunLevel {
                    texel,
                    slices,
                    maximum_age: 0.5,
                })
                .collect::<Vec<_>>()
                .try_into()
                .expect("three levels"),
            ground_size: 64,
            lowest_elevation: 2.0_f64.to_radians(),
            border_fraction: 0.1,
        },
    }
}

#[test]
#[ignore = "focused diagnosis writes stage snapshots; run explicitly under the GPU lock"]
#[expect(
    clippy::cast_possible_truncation,
    reason = "fixed fixture coordinates narrow to the production shader precision"
)]
fn lighting_stage_snapshots() {
    let Some(thrum_test_support::Opened {
        gpu, device, queue, ..
    }) = thrum_test_support::open(
        "cloud lighting diagnosis",
        Some(wgpu::Backend::Metal),
        thrum_test_support::Profile::Portable,
        &thrum_test_support::Restriction::default(),
    )
    else {
        return;
    };
    let caps = thrum_render::capabilities::DeviceCapabilities::capture(&gpu.adapter, &device, 1);
    let state = State::new(
        thrum_cloud_model::Parameters {
            coverage: 0.45,
            kind: 1.0,
            wind: [0.0; 2],
            time_scale: 1.0,
        },
        5.0,
        0,
    )
    .expect("static weather");
    let c = config();
    let field = Field::new(c.seed, c.model, c.types.clone()).expect("field");
    let mut centre = [0.0; 2];
    let mut thickest = 0.0;
    for x in -12..12 {
        for z in -12..12 {
            let p = [f64::from(x) * 250.0, f64::from(z) * 250.0];
            let column = field.column(p, 0.0, state.parameters());
            if column.optical_depth > thickest {
                thickest = column.optical_depth;
                centre = p;
            }
        }
    }
    assert!(thickest > 10.0, "occupied cloud fixture");
    let column = field.column(centre, 0.0, state.parameters());
    let root = Path::new("../../tmp/clouds-lighting-diagnosis");
    std::fs::create_dir_all(root).expect("diagnostic directory");
    for elevation in [60.0_f64, 10.0] {
        let sun = [
            0.0,
            elevation.to_radians().sin(),
            elevation.to_radians().cos(),
        ];
        for (name, dx, height, offset) in [
            ("side", 0.0, 0.45, 2400.0),
            ("base", 0.0, 0.04, 800.0),
            ("edge", 600.0, 0.45, 2400.0),
        ] {
            let target = [
                centre[0] + dx,
                1600.0 + (column.top - 1600.0) * height,
                centre[1],
            ];
            let camera = [target[0], 1200.0, target[2] + offset];
            let shade = Shade::new(config())
                .expect("shade")
                .with_sky(crate::SkyProfile {
                    extent: [258, 258],
                    step: 15.0,
                    light_samples: 3,
                    refresh_stride: 1,
                })
                .expect("sky");
            shade
                .input()
                .publish(Arc::new(state.clone()))
                .expect("weather");
            let textures = Arc::new(Mutex::new(None));
            let buffers = Arc::new(Mutex::new(None));
            let observed = Observed {
                probe: None,
                shade,
                output: Arc::clone(&textures),
                buffers: Arc::clone(&buffers),
                reader: None,
                local_light: None,
            };
            pollster::block_on(fixture::run(
                &device,
                &caps,
                &queue,
                Box::new(observed),
                camera.map(|v| v as f32),
                target.map(|v| v as f32),
                sun.map(|v| v as f32),
            ));
            let path = root.join(format!("{elevation}-{name}"));
            std::fs::create_dir_all(&path).expect("case directory");
            for (i, t) in textures
                .lock()
                .expect("textures")
                .as_ref()
                .expect("prepared")
                .iter()
                .enumerate()
            {
                let packed = thrum_test_support::readback::texture(
                    &device,
                    &queue,
                    t,
                    thrum_test_support::readback::Mip::level(0),
                    ..,
                );
                std::fs::write(path.join(format!("texture-{i}.bin")), packed)
                    .expect("texture snapshot");
            }
            for (i, b) in buffers
                .lock()
                .expect("buffers")
                .as_ref()
                .expect("prepared")
                .iter()
                .enumerate()
            {
                let bytes = thrum_test_support::readback::buffer(&device, &queue, b, ..);
                if i == 0 {
                    let count =
                        f32::from_le_bytes(bytes[112..116].try_into().expect("sample count"));
                    assert!(count > 0.0, "each diagnostic ray crosses occupied cloud");
                }
                std::fs::write(path.join(format!("buffer-{i}.bin")), bytes).expect("snapshot");
            }
            // Weather coordinates are fixed by the uploaded camera and zero travel.
            let mut map = WeatherMap::new(
                &thrum_render::runtime::DeviceSite::untracked(device.clone()),
                39,
                c.model,
                c.types.clone(),
                c.weather.clone(),
            )
            .expect("mapping reference");
            map.upload(
                &queue,
                EffectTime {
                    epoch: 1,
                    timeline: 1,
                    tick: 0,
                    tick_duration: Duration::from_secs_f64(1.0 / 60.0),
                    alpha: 1.0,
                    display_phase: 1.0,
                    capture: false,
                },
                &state,
                [camera[0], camera[2]],
            )
            .expect("mapping");
            let origins: Vec<_> = map
                .origins()
                .iter()
                .zip(&c.weather.texels)
                .map(|(p, t)| format!("{} {} {t}", p[0], p[1]))
                .collect();
            std::fs::write(path.join("mapping.txt"), origins.join("\n")).expect("mapping snapshot");
        }
    }
    valley_plume_stage_comparison();
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "fixed fixture coordinates and non-negative sample counts narrow to shader precision"
)]
fn valley_plume_stage_comparison() {
    let Some(thrum_test_support::Opened {
        gpu, device, queue, ..
    }) = thrum_test_support::open(
        "valley plume stage comparison",
        Some(wgpu::Backend::Metal),
        thrum_test_support::Profile::Portable,
        &thrum_test_support::Restriction::default(),
    )
    else {
        return;
    };
    let caps = thrum_render::capabilities::DeviceCapabilities::capture(&gpu.adapter, &device, 1);
    let state = State::new(
        thrum_cloud_model::Parameters {
            coverage: 0.40,
            kind: 1.0,
            wind: [0.0; 2],
            time_scale: 1.0,
        },
        5.0,
        0,
    )
    .expect("static weather");
    let c = config();
    let field = Field::new(c.seed, c.model, c.types.clone())
        .expect("plume field")
        .with_heaped_form(HeapedForm::Plumes);
    let mut centre = [0.0; 2];
    let mut thickest = 0.0;
    for x in -20..20 {
        for z in -20..20 {
            let p = [f64::from(x) * 250.0, f64::from(z) * 250.0];
            let column = field.column(p, 0.0, state.parameters());
            if column.optical_depth > thickest {
                thickest = column.optical_depth;
                centre = p;
            }
        }
    }
    assert!(thickest > 10.0, "occupied plume bank");
    let column = field.column(centre, 0.0, state.parameters());
    let shared_altitude = 1600.0 + (column.top - 1600.0) * 0.65;
    // Walk +Z (toward the Sun) to find the sunward shoulder that still has dense cloud at shared_altitude.
    let mut sunward_dz = 0.0_f64;
    for step in 1..=20 {
        let dz = f64::from(step) * 100.0;
        let c_edge = field.column([centre[0], centre[1] + dz], 0.0, state.parameters());
        if c_edge.optical_depth > 8.0 && c_edge.top > shared_altitude + 250.0 {
            sunward_dz = dz;
        } else {
            break;
        }
    }
    let shoulder_dz = (sunward_dz - 250.0).max(100.0);
    // Sun from +Z; two parallel perpendicular rays (from +X) have identical view direction,
    // altitude, range, and aerial perspective, isolating exposed shoulder vs. sheltered recess.
    for (label, elevation) in [("10deg", 10.0_f64), ("1deg-sunset", 1.0_f64)] {
        let sun = [
            0.0,
            elevation.to_radians().sin(),
            elevation.to_radians().cos(),
        ];
        let mut results = Vec::new();
        for (probe_name, dz) in [
            ("exposed-shoulder", shoulder_dz),
            ("sheltered-recess", -300.0_f64),
        ] {
            let target = [centre[0], shared_altitude, centre[1] + dz];
            let camera = [centre[0] + 3200.0, 280.0, centre[1] + dz];
            let shade = Shade::new(config())
                .expect("shade")
                .with_heaped_form(HeapedForm::Plumes)
                .with_sky(crate::SkyProfile {
                    extent: [258, 258],
                    step: 42.0,
                    light_samples: 0,
                    refresh_stride: 1,
                })
                .expect("sky");
            shade
                .input()
                .publish(Arc::new(state.clone()))
                .expect("weather");
            let textures = Arc::new(Mutex::new(None));
            let buffers = Arc::new(Mutex::new(None));
            let observed = Observed {
                probe: None,
                shade,
                output: Arc::clone(&textures),
                buffers: Arc::clone(&buffers),
                reader: None,
                local_light: None,
            };
            pollster::block_on(fixture::run(
                &device,
                &caps,
                &queue,
                Box::new(observed),
                camera.map(|v| v as f32),
                target.map(|v| v as f32),
                sun.map(|v| v as f32),
            ));
            let bytes = {
                let locked = buffers.lock().expect("buffers");
                let b = &locked.as_ref().expect("prepared")[0];
                thrum_test_support::readback::buffer(&device, &queue, b, ..)
            };
            let vec4 = |idx: usize| -> [f32; 4] {
                let o = idx * 16;
                [
                    f32::from_le_bytes(bytes[o..o + 4].try_into().unwrap()),
                    f32::from_le_bytes(bytes[o + 4..o + 8].try_into().unwrap()),
                    f32::from_le_bytes(bytes[o + 8..o + 12].try_into().unwrap()),
                    f32::from_le_bytes(bytes[o + 12..o + 16].try_into().unwrap()),
                ]
            };
            let scale = vec4(0)[3];
            let sky = vec4(3);
            let count = vec4(7)[0] as usize;
            assert!(count > 0, "{label} {probe_name} ray crosses plume");
            let mut pre = [0.0_f64; 3];
            let mut post = [0.0_f64; 3];
            let mut trans = 1.0_f64;
            let mut tau_v = 0.0_f64;
            let mut w_stau = 0.0_f64;
            let mut w_sum = 0.0_f64;
            for i in 0..count {
                let base = 8 + i * 8;
                let s = vec4(base + 1);
                let seg = vec4(base + 5);
                let air_t = vec4(base + 6);
                let air_s = vec4(base + 7);
                let removed = trans * (1.0 - f64::from(seg[3]));
                w_stau += removed * f64::from(s[1]);
                w_sum += removed;
                tau_v += f64::from(s[0]) * f64::from(s[2]);
                for c in 0..3 {
                    pre[c] += trans * f64::from(seg[c]);
                    post[c] += trans
                        * (f64::from(seg[c]) * f64::from(air_t[c])
                            + (1.0 - f64::from(seg[3])) * f64::from(air_s[c]));
                }
                trans *= f64::from(seg[3]);
            }
            let lum = |v: [f64; 3]| 0.2126 * v[0] + 0.7152 * v[1] + 0.0722 * v[2];
            let pre_lin = pre.map(|v| v * f64::from(scale));
            let post_lin = post.map(|v| v * f64::from(scale));
            let disp_lin = std::array::from_fn::<f64, 3, _>(|c| {
                (f64::from(sky[c]) * trans + post[c]) * f64::from(scale)
            });
            let mean_stau = w_stau / w_sum.max(1e-8);
            println!(
                "valley_plume {label} {probe_name}: alt={shared_altitude:.1}m samples={count} tau_v={tau_v:.2} T={trans:.4} mean_sun_tau={mean_stau:.2} pre_Y={:.4} post_Y={:.4} disp_Y={:.4} pre_rgb=({:.3},{:.3},{:.3}) post_rgb=({:.3},{:.3},{:.3})",
                lum(pre_lin),
                lum(post_lin),
                lum(disp_lin),
                pre_lin[0],
                pre_lin[1],
                pre_lin[2],
                post_lin[0],
                post_lin[1],
                post_lin[2],
            );
            results.push((lum(pre_lin), lum(post_lin), lum(disp_lin), mean_stau));
        }
        assert!(
            results[0].0 > results[1].0 && results[0].1 > results[1].1,
            "{label}: exposed shoulder must be brighter than sheltered recess at the same altitude"
        );
    }
}

/// WP43: the heaped density reader knob reaches the view the shaders read on
/// every commit, even though it invalidates nothing.
#[test]
fn reader_knob_selects_the_formation_walk_in_the_submitted_view() {
    let Some(thrum_test_support::Opened {
        gpu, device, queue, ..
    }) = thrum_test_support::open(
        "cloud heaped reader knob",
        None,
        thrum_test_support::Profile::Portable,
        &thrum_test_support::Restriction::default(),
    )
    else {
        return;
    };
    let caps = thrum_render::capabilities::DeviceCapabilities::capture(&gpu.adapter, &device, 1);
    let state = State::new(
        thrum_cloud_model::Parameters {
            coverage: 0.45,
            kind: 1.0,
            wind: [0.0; 2],
            time_scale: 1.0,
        },
        5.0,
        0,
    )
    .expect("static weather");
    let mut c = config();
    c.volume.coarse = vec![crate::CoarseLevel {
        voxel: [200.0, 100.0],
        side: 4,
    }];
    c.volume.coarse_slots = 16;
    let shade = Shade::new(c)
        .expect("shade")
        .with_heaped_form(HeapedForm::Plumes)
        .with_sky(crate::SkyProfile {
            extent: [258, 258],
            step: 42.0,
            light_samples: 0,
            refresh_stride: 1,
        })
        .expect("sky");
    assert_eq!(
        shade
            .quality_knobs()
            .iter()
            .find(|knob| knob.name == quality::READER)
            .map(|knob| knob.value),
        Some(0),
        "coarse levels declare the reader knob, sparse by default"
    );
    shade.input().publish(Arc::new(state)).expect("weather");
    let reader = Arc::new(Mutex::new(Vec::new()));
    let observed = Observed {
        probe: None,
        shade,
        output: Arc::new(Mutex::new(None)),
        buffers: Arc::new(Mutex::new(None)),
        reader: Some(Arc::clone(&reader)),
        local_light: None,
    };
    pollster::block_on(fixture::run(
        &device,
        &caps,
        &queue,
        Box::new(observed),
        [0.0, 1200.0, 0.0],
        [0.0, 1800.0, -3000.0],
        [0.0, 0.5, 0.866],
    ));
    let records = reader.lock().expect("reader").clone();
    assert!(!records.is_empty(), "a submitted recording");
    assert!(
        records.iter().all(|&(walks, word)| walks && word == 1),
        "the walk selection reaches the submitted view: {records:?}"
    );
}

/// WP46: the `cloud local light` knob reaches the selection word the trace
/// reads on every commit, even though it invalidates nothing.
#[test]
fn local_light_knob_selects_the_taps_in_the_submitted_header() {
    let Some(thrum_test_support::Opened {
        gpu, device, queue, ..
    }) = thrum_test_support::open(
        "cloud local light knob",
        None,
        thrum_test_support::Profile::Portable,
        &thrum_test_support::Restriction::default(),
    )
    else {
        return;
    };
    let caps = thrum_render::capabilities::DeviceCapabilities::capture(&gpu.adapter, &device, 1);
    let state = State::new(
        thrum_cloud_model::Parameters {
            coverage: 0.45,
            kind: 1.0,
            wind: [0.0; 2],
            time_scale: 1.0,
        },
        5.0,
        0,
    )
    .expect("static weather");
    let mut c = config();
    c.volume.coarse = vec![crate::CoarseLevel {
        voxel: [200.0, 100.0],
        side: 4,
    }];
    c.volume.coarse_slots = 16;
    let shade = Shade::new(c.clone())
        .expect("shade")
        .with_heaped_form(HeapedForm::Plumes)
        .with_sky(crate::SkyProfile {
            extent: [258, 258],
            step: 42.0,
            light_samples: 0,
            refresh_stride: 1,
        })
        .expect("sky");
    assert_eq!(
        shade
            .quality_knobs()
            .iter()
            .find(|knob| knob.name == quality::LOCAL_LIGHT)
            .map(|knob| knob.value),
        Some(0),
        "coarse levels declare the local light knob, the cache by default"
    );
    drop(shade);
    for value in [0, 1] {
        let shade = Shade::new(c.clone())
            .expect("shade")
            .with_heaped_form(HeapedForm::Plumes)
            .with_sky(crate::SkyProfile {
                extent: [258, 258],
                step: 42.0,
                light_samples: 0,
                refresh_stride: 1,
            })
            .expect("sky");
        shade
            .input()
            .publish(Arc::new(state.clone()))
            .expect("weather");
        let words = Arc::new(Mutex::new(Vec::new()));
        let observed = Observed {
            probe: None,
            shade,
            output: Arc::new(Mutex::new(None)),
            buffers: Arc::new(Mutex::new(None)),
            reader: None,
            local_light: Some((value, Arc::clone(&words))),
        };
        pollster::block_on(fixture::run(
            &device,
            &caps,
            &queue,
            Box::new(observed),
            [0.0, 1200.0, 0.0],
            [0.0, 1800.0, -3000.0],
            [0.0, 0.5, 0.866],
        ));
        let words = words.lock().expect("local light").clone();
        assert!(!words.is_empty(), "a submitted recording");
        assert!(
            words.iter().all(|&word| word == value),
            "knob {value} reaches the submitted header: {words:?}"
        );
    }
}
