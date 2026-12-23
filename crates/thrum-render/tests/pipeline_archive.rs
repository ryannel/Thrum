//! Render and compute pipelines round-trip and recover from misses through the public wgpu cache API.

thrum_test_support::macos_gpu_test! {
    fn metal_pipeline_cache_round_trip_and_archive_miss() {
        metal::round_trip_and_archive_miss();
    }
}

#[cfg(target_os = "macos")]
mod metal {

    use std::{borrow::Cow, env, fs, path::Path, process::Command};
    use thrum_render::capabilities::{HardwareFeature, HardwareRequest};
    use thrum_test_support::{Profile, Restriction, Scratch};
    use wgpu::hal::metal::{ArchiveOutcome, with_archive_policy, with_archive_repair};

    const MODE: &str = "THRUM_TEST_PIPELINE_ARCHIVE_MODE";
    const FILE: &str = "THRUM_TEST_PIPELINE_ARCHIVE_FILE";
    // The test's name in the package's `it` program.
    const TEST: &str = "pipeline_archive::metal_pipeline_cache_round_trip_and_archive_miss";
    const SHADER: &str = "
@compute @workgroup_size(1) fn compute_main() {}
@vertex fn vertex_main() -> @builtin(position) vec4f {
    return vec4f(0.0, 0.0, 0.0, 1.0);
}
@fragment fn fragment_main() -> @location(0) vec4f {
    return vec4f(1.0);
}
";
    const OMITTED_SHADER: &str = "
@compute @workgroup_size(2) fn omitted_compute() {}
@vertex fn omitted_vertex() -> @builtin(position) vec4f {
    return vec4f(0.25, -0.25, 0.0, 1.0);
}
@fragment fn omitted_fragment() -> @location(0) vec4f {
    return vec4f(0.25, 0.5, 0.75, 1.0);
}
";

    #[derive(Clone, Copy)]
    enum ModePolicy {
        Strict,
        Fallback,
        Repair,
    }

    impl ModePolicy {
        fn run<T>(self, create: impl FnOnce() -> T) -> (T, ArchiveOutcome) {
            match self {
                Self::Strict => with_archive_policy(true, create),
                Self::Fallback => with_archive_policy(false, create),
                Self::Repair => with_archive_repair(create),
            }
        }
    }

    pub(super) fn round_trip_and_archive_miss() {
        if let Ok(mode) = env::var(MODE) {
            let file = env::var_os(FILE).expect("archive file");
            child(&mode, Path::new(&file));
            return;
        }
        let scratch = Scratch::new("public-pipeline-archive");
        let path = scratch.join("cache");
        for mode in [
            "harvest",
            "read",
            "wrong-adapter",
            "miss-strict",
            "miss-fallback",
            "miss-repair",
            "repaired-strict",
        ] {
            let output = Command::new(env::current_exe().expect("test executable"))
                .args(["--exact", TEST, "--nocapture"])
                .env(MODE, mode)
                .env(FILE, &path)
                .output()
                .expect("fresh test process");
            assert!(
                output.status.success(),
                "{mode}: {}\n{}",
                String::from_utf8_lossy(&output.stdout),
                String::from_utf8_lossy(&output.stderr)
            );
            // libtest passes when no test matches `--exact`, so a renamed test would otherwise run nothing.
            assert!(
                String::from_utf8_lossy(&output.stdout).contains("running 1 test"),
                "{mode}: the child ran no test of that name"
            );
        }
    }

    fn create_compute(
        device: &wgpu::Device,
        module: &wgpu::ShaderModule,
        cache: &wgpu::PipelineCache,
        label: &str,
        entry_point: &str,
    ) -> wgpu::ComputePipeline {
        device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some(label),
            layout: None,
            module,
            entry_point: Some(entry_point),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            cache: Some(cache),
        })
    }

    fn create_render(
        device: &wgpu::Device,
        module: &wgpu::ShaderModule,
        cache: &wgpu::PipelineCache,
        label: &str,
        vertex_entry: &str,
        fragment_entry: &str,
    ) -> wgpu::RenderPipeline {
        device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some(label),
            layout: None,
            vertex: wgpu::VertexState {
                module,
                entry_point: Some(vertex_entry),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                buffers: &[],
            },
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            fragment: Some(wgpu::FragmentState {
                module,
                entry_point: Some(fragment_entry),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                targets: &[Some(wgpu::TextureFormat::Rgba8Unorm.into())],
            }),
            multiview_mask: None,
            cache: Some(cache),
        })
    }

    fn assert_valid<T>(device: &wgpu::Device, create: impl FnOnce() -> T) -> T {
        let validation = device.push_error_scope(wgpu::ErrorFilter::Validation);
        let internal = device.push_error_scope(wgpu::ErrorFilter::Internal);
        let value = create();
        let internal_err = pollster::block_on(internal.pop());
        assert!(
            internal_err.is_none(),
            "unexpected internal error: {internal_err:?}"
        );
        let validation_err = pollster::block_on(validation.pop());
        assert!(
            validation_err.is_none(),
            "unexpected validation error: {validation_err:?}"
        );
        value
    }

    fn assert_internal_error<T>(device: &wgpu::Device, create: impl FnOnce() -> T) -> T {
        let internal = device.push_error_scope(wgpu::ErrorFilter::Internal);
        let value = create();
        assert!(
            pollster::block_on(internal.pop()).is_some(),
            "expected strict archive miss to fail pipeline creation"
        );
        value
    }

    fn assert_pair_outcome(
        device: &wgpu::Device,
        module: &wgpu::ShaderModule,
        cache: &wgpu::PipelineCache,
        prefix: &str,
        entries: (&str, &str, &str),
        policy: ModePolicy,
        expected: ArchiveOutcome,
    ) {
        let (_, compute) = assert_valid(device, || {
            policy.run(|| {
                create_compute(
                    device,
                    module,
                    cache,
                    &format!("{prefix} compute"),
                    entries.0,
                )
            })
        });
        assert_eq!(compute, expected);
        let (_, render) = assert_valid(device, || {
            policy.run(|| {
                create_render(
                    device,
                    module,
                    cache,
                    &format!("{prefix} render"),
                    entries.1,
                    entries.2,
                )
            })
        });
        assert_eq!(render, expected);
    }

    fn assert_strict_miss_pair(
        device: &wgpu::Device,
        omitted: &wgpu::ShaderModule,
        cache: &wgpu::PipelineCache,
    ) {
        let (_, compute_miss) = assert_internal_error(device, || {
            with_archive_policy(true, || {
                create_compute(device, omitted, cache, "omitted compute", "omitted_compute")
            })
        });
        assert_eq!(compute_miss, ArchiveOutcome::Miss);
        let (_, render_miss) = assert_internal_error(device, || {
            with_archive_policy(true, || {
                create_render(
                    device,
                    omitted,
                    cache,
                    "omitted render",
                    "omitted_vertex",
                    "omitted_fragment",
                )
            })
        });
        assert_eq!(render_miss, ArchiveOutcome::Miss);
    }

    fn run_miss_mode(
        mode: &str,
        file: &Path,
        device: &wgpu::Device,
        module: &wgpu::ShaderModule,
        data: &[u8],
    ) {
        let omitted = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: None,
            source: wgpu::ShaderSource::Wgsl(Cow::Borrowed(OMITTED_SHADER)),
        });
        let base_entries = ("compute_main", "vertex_main", "fragment_main");
        let omitted_entries = ("omitted_compute", "omitted_vertex", "omitted_fragment");

        match mode {
            "miss-strict" => {
                let cache = cache(device, Some(data));
                assert_pair_outcome(
                    device,
                    module,
                    &cache,
                    "archive",
                    base_entries,
                    ModePolicy::Strict,
                    ArchiveOutcome::Hit,
                );
                assert_strict_miss_pair(device, &omitted, &cache);
            }
            "miss-fallback" => {
                let cache = cache(device, Some(data));
                assert_pair_outcome(
                    device,
                    &omitted,
                    &cache,
                    "omitted",
                    omitted_entries,
                    ModePolicy::Fallback,
                    ArchiveOutcome::Miss,
                );
            }
            "miss-repair" => {
                let (cache, import_outcome) =
                    assert_valid(device, || with_archive_repair(|| cache(device, Some(data))));
                assert_ne!(import_outcome, ArchiveOutcome::Unavailable);
                assert_pair_outcome(
                    device,
                    module,
                    &cache,
                    "archive",
                    base_entries,
                    ModePolicy::Repair,
                    ArchiveOutcome::Hit,
                );
                assert_pair_outcome(
                    device,
                    &omitted,
                    &cache,
                    "omitted",
                    omitted_entries,
                    ModePolicy::Repair,
                    ArchiveOutcome::Miss,
                );
                let repaired = cache.get_data().expect("repaired pipeline cache data");
                assert!(repaired.starts_with(b"WGPUPLCH") && repaired.len() > data.len());
                fs::write(file, repaired).expect("persist repaired archive");
            }
            "repaired-strict" => {
                let cache = cache(device, Some(data));
                assert_pair_outcome(
                    device,
                    module,
                    &cache,
                    "archive",
                    base_entries,
                    ModePolicy::Strict,
                    ArchiveOutcome::Hit,
                );
                assert_pair_outcome(
                    device,
                    &omitted,
                    &cache,
                    "omitted",
                    omitted_entries,
                    ModePolicy::Strict,
                    ArchiveOutcome::Hit,
                );
            }
            other => panic!("unexpected archive witness mode {other}"),
        }
    }

    fn child(mode: &str, file: &Path) {
        let gpu = thrum_test_support::gpu(TEST, Some(wgpu::Backend::Metal))
            .expect("Metal adapter for the public pipeline cache witness");
        assert!(
            gpu.adapter
                .features()
                .contains(wgpu::Features::PIPELINE_CACHE)
        );
        let (device, _queue, _) = gpu
            .device_with_hardware(
                Profile::Native,
                &Restriction::default(),
                1,
                &[HardwareRequest {
                    feature: HardwareFeature::MetalPipelineArchive,
                    required: true,
                }],
            )
            .expect("Metal device with pipeline cache");
        let mut data = (mode != "harvest").then(|| fs::read(file).expect("saved cache"));
        if mode == "wrong-adapter" {
            // The pinned wgpu header has a backend byte at offset 16 and starts
            // its adapter key at 17. Leave the native archive bytes untouched.
            data.as_mut().expect("cache from get_data")[17] ^= 1;
            let scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
            drop(cache(&device, data.as_deref()));
            let failure =
                pollster::block_on(scope.pop()).expect("adapter mismatch must be rejected");
            assert!(
                failure.to_string().contains("different device"),
                "{failure}"
            );
            return;
        }
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: None,
            source: wgpu::ShaderSource::Wgsl(Cow::Borrowed(SHADER)),
        });
        if mode == "harvest" || mode == "read" {
            let cache = cache(&device, data.as_deref());
            let expected = if mode == "harvest" {
                ArchiveOutcome::Unused
            } else {
                ArchiveOutcome::Hit
            };
            assert_pair_outcome(
                &device,
                &module,
                &cache,
                "archive",
                ("compute_main", "vertex_main", "fragment_main"),
                ModePolicy::Strict,
                expected,
            );
            if mode == "harvest" {
                let bytes = cache.get_data().expect("public pipeline cache data");
                assert!(bytes.starts_with(b"WGPUPLCH") && bytes.len() > 64);
                fs::write(file, bytes).expect("persist archive");
            }
            return;
        }
        run_miss_mode(
            mode,
            file,
            &device,
            &module,
            data.as_deref().expect("prior archive"),
        );
    }

    #[expect(
        unsafe_code,
        reason = "exercise the public cache validation and Metal round trip"
    )]
    fn cache(device: &wgpu::Device, data: Option<&[u8]>) -> wgpu::PipelineCache {
        // SAFETY: Data comes from get_data on the same adapter. The negative control
        // changes only core's adapter-key field, which core checks before native import.
        unsafe {
            device.create_pipeline_cache(&wgpu::PipelineCacheDescriptor {
                label: Some("public archive witness"),
                data,
                fallback: false,
            })
        }
    }
}
