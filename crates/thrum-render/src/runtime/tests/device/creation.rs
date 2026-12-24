//! G3t D0.3 witnesses: pipeline events on the generation-owned site, by thread
//! and declared phase, the play guard, and the live-object delta diagnostic.
//!
//! Each ledger is reached only through its own [`DeviceSite`], so every
//! assertion reads exact totals: no thread filtering, and tests running in
//! parallel on their own instances cannot reach one another's ledgers.

use super::{Duration, FrameLighting, Host, Policy, SyntheticLight, gpu, host, surface};
use crate::capabilities::DeviceCapabilities;
use crate::runtime::{
    CreationPhase, DeviceSite, Instrumentation, NativeSites, PipelineKind, PipelineRow,
};
use std::time::Instant;

fn retire(host: &mut Host) {
    // Each poll gets what is left of the one deadline, as before the conversion.
    let deadline = Instant::now() + Duration::from_secs(10);
    thrum_test_support::wait::until(
        "creation test frame did not retire",
        Duration::from_secs(10),
        || {
            if host.pending_frames() == 0 {
                return Some(());
            }
            let timeout = deadline.saturating_duration_since(Instant::now());
            if timeout.is_zero() {
                return None;
            }
            host.device
                .poll(wgpu::PollType::Wait {
                    submission_index: None,
                    timeout: Some(timeout),
                })
                .expect("wait for frame");
            while host.poll_completed().expect("collect frame").is_some() {}
            None
        },
    );
}

/// The host generation's site, as its capabilities hold it.
fn site(host: &Host) -> DeviceSite {
    host.prepared.capabilities().site().clone()
}

/// The test's own drawable, charged to a fixture transition rather than play.
fn drawable(host: &Host, extent: [u32; 2]) -> wgpu::Texture {
    let profile = surface();
    let _fixture = host.creations.region(CreationPhase::Transition, "fixture");
    host.device.create_texture(&wgpu::TextureDescriptor {
        label: Some("creation-test drawable"),
        size: wgpu::Extent3d {
            width: extent[0],
            height: extent[1],
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: profile.format,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
        view_formats: &[],
    })
}

/// Submit and retire `frames` presented frames.
fn play(host: &mut Host, texture: &wgpu::Texture, frames: usize) {
    let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
    let output = super::super::super::SurfaceOutput {
        view: &view,
        extent: [texture.width(), texture.height()],
    };
    for _ in 0..frames {
        let report = host.drive(Duration::ZERO, Some(&output)).expect("frame");
        assert!(report.submitted && report.surface_presented);
        retire(host);
    }
}

/// A pipeline built through the production seam: the lazy hitch the guard
/// exists for when no region is declared.
fn lazy_pipeline(site: &DeviceSite) -> crate::runtime::ComputePipeline {
    let module = site.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("intentional shader"),
        source: wgpu::ShaderSource::Wgsl("@compute @workgroup_size(1) fn main() {}".into()),
    });
    site.compute(&wgpu::ComputePipelineDescriptor {
        label: Some("intentional pipeline"),
        layout: None,
        module: &module,
        entry_point: Some("main"),
        compilation_options: wgpu::PipelineCompilationOptions::default(),
        cache: None,
    })
}

fn this_thread() -> String {
    std::thread::current()
        .name()
        .expect("libtest names its threads")
        .to_owned()
}

fn pipeline_row<'a>(rows: &'a [PipelineRow], label: &str) -> Option<&'a PipelineRow> {
    rows.iter().find(|row| row.label == label)
}

/// Close a live-object window, so the deltas so far are charged.
fn flush(host: &Host) {
    drop(host.creations.region(CreationPhase::Transition, "flush"));
}

#[test]
fn play_builds_nothing_and_transitions_are_charged_to_their_thread() {
    pollster::block_on(async {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
        let Some(test_gpu) = thrum_test_support::gpu_on(
            "play_builds_nothing_and_transitions_are_charged_to_their_thread",
            &instance,
        ) else {
            return;
        };
        let (capabilities, queue) = gpu(&test_gpu, 7).await;
        let mut host = host(&capabilities, &queue, Policy::default()).await;
        let report = host.creation_report();
        assert_eq!(report.generation, 7);
        assert!(report.ready);
        assert_eq!(report.native, NativeSites::Absent);
        assert_eq!(report.instrumentation, Instrumentation::Counted, "{report}");
        let build = pipeline_row(&report.pipelines, "host").expect("host build events");
        assert_eq!(
            (build.phase, build.thread.as_str()),
            (CreationPhase::Build, this_thread().as_str())
        );
        // The events count every pipeline the build created through the seam,
        // and agree with the live delta of the same serialized window.
        let delta = report.phase(CreationPhase::Build);
        assert_eq!(
            i64::try_from(build.render),
            Ok(delta.render_pipelines),
            "{report}"
        );
        assert_eq!(
            i64::try_from(build.compute),
            Ok(delta.compute_pipelines),
            "{report}"
        );

        let texture = drawable(&host, [64, 64]);
        play(&mut host, &texture, 6);
        host.resize_surface([96, 48]).expect("resize");
        let resized = drawable(&host, [96, 48]);
        play(&mut host, &resized, 2);
        let _capture = host.capture_pixels().expect("capture");
        play(&mut host, &resized, 2);

        // A visual generation prepared on another thread shares the
        // generation's site, and is a transition there.
        let inputs = host.visual_prepare_inputs();
        let prepared = std::thread::Builder::new()
            .name("visual-preparation".to_owned())
            .spawn(move || {
                pollster::block_on(inputs.prepare(
                    FrameLighting::Diagnostic(SyntheticLight::default()),
                    1.0,
                    None,
                ))
            })
            .expect("spawn")
            .join()
            .expect("join");
        let mut prepared = prepared.expect("visual candidate");
        assert!(host.publish_visual(&mut prepared).expect("publish"));
        drop(prepared);
        play(&mut host, &resized, 4);
        flush(&host);

        let report = host.creation_report();
        assert_eq!(report.frames, 14, "{report}");
        assert_eq!(report.violations, 0, "{report}");
        assert_eq!(report.pipeline_events(CreationPhase::Play), 0, "{report}");
        let prepare = pipeline_row(&report.pipelines, "prepare-visual").expect("prepare events");
        assert_eq!(prepare.phase, CreationPhase::Transition);
        assert_eq!(prepare.thread, "visual-preparation");
        assert!(prepare.render > 0, "{report}");
        // Live deltas: the detached preparation's windows are unattributed;
        // every serialized host window is attributed.
        let delta = report
            .rows
            .iter()
            .find(|row| row.label == "prepare-visual")
            .expect("prepare delta");
        assert_eq!(delta.unattributed, delta.windows, "{report}");
        assert!(
            report
                .rows
                .iter()
                .filter(|row| row.label != "prepare-visual")
                .all(|row| row.unattributed == 0 && row.thread == this_thread()),
            "{report}"
        );
        println!("creation report: {report}");
    });
}

#[test]
fn retained_and_created_then_dropped_play_pipelines_both_fail_the_guard() {
    pollster::block_on(async {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
        let Some(test_gpu) = thrum_test_support::gpu_on(
            "retained_and_created_then_dropped_play_pipelines_both_fail_the_guard",
            &instance,
        ) else {
            return;
        };
        let (capabilities, queue) = gpu(&test_gpu, 7).await;
        let mut host = host(&capabilities, &queue, Policy::default()).await;
        let site = site(&host);
        let texture = drawable(&host, [64, 64]);
        play(&mut host, &texture, 3);
        assert_eq!(host.creation_report().violations, 0);

        // Retained: built and kept between frames.
        let kept = lazy_pipeline(&site);
        play(&mut host, &texture, 1);
        let report = host.creation_report();
        assert_eq!(report.violations, 1, "{report}");
        let violation = &report.first_violations[0];
        assert_eq!(
            (
                violation.thread.as_str(),
                violation.after_frame,
                violation.kind
            ),
            (this_thread().as_str(), 3, PipelineKind::Compute)
        );

        // Created then dropped inside one window: the live delta nets to zero,
        // the event does not.
        flush(&host);
        let delta_before = host.creation_report().phase(CreationPhase::Play);
        drop(lazy_pipeline(&site));
        play(&mut host, &texture, 1);
        flush(&host);
        let report = host.creation_report();
        assert_eq!(report.violations, 2, "{report}");
        assert_eq!(
            report.phase(CreationPhase::Play).compute_pipelines,
            delta_before.compute_pipelines,
            "the live delta misses a create-and-drop: {report}"
        );

        // The same creation inside a declared transition is not a violation.
        let region = host
            .creations
            .region(CreationPhase::Transition, "intentional");
        let also_kept = lazy_pipeline(&site);
        drop(region);
        play(&mut host, &texture, 1);
        let report = host.creation_report();
        assert_eq!(report.violations, 2, "{report}");
        let row = pipeline_row(&report.pipelines, "intentional").expect("scoped event");
        assert_eq!((row.phase, row.compute), (CreationPhase::Transition, 1));
        drop((kept, also_kept));
    });
}

#[test]
fn a_cloned_record_shares_the_site_and_a_recaptured_handle_reaches_nothing() {
    pollster::block_on(async {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
        let Some(test_gpu) = thrum_test_support::gpu_on(
            "a_cloned_record_shares_the_site_and_a_recaptured_handle_reaches_nothing",
            &instance,
        ) else {
            return;
        };
        let (capabilities, queue) = gpu(&test_gpu, 7).await;
        let mut host = host(&capabilities, &queue, Policy::default()).await;
        let texture = drawable(&host, [64, 64]);
        play(&mut host, &texture, 1);
        // Re-capturing the generation's raw handle is no identity: its site is
        // untracked, so nothing reaches the generation's ledger.
        let recaptured = DeviceCapabilities::capture_device(&host.device, 7);
        assert!(recaptured.matches(&host.device));
        let raw = DeviceSite::untracked(host.device.clone());
        let unseen = (lazy_pipeline(recaptured.site()), lazy_pipeline(&raw));
        play(&mut host, &texture, 1);
        let report = host.creation_report();
        assert_eq!(report.violations, 0, "{report}");
        assert_eq!(report.pipeline_events(CreationPhase::Play), 0, "{report}");
        // A clone of the captured record is the same generation.
        let cloned = capabilities.clone();
        let seen = lazy_pipeline(cloned.site());
        play(&mut host, &texture, 1);
        let report = host.creation_report();
        assert_eq!(report.violations, 1, "{report}");
        drop((unseen, seen));
    });
}

#[test]
fn a_same_id_device_of_another_instance_never_reaches_the_ledger() {
    pollster::block_on(async {
        let first = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
        let second = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
        let test = "a_same_id_device_of_another_instance_never_reaches_the_ledger";
        let Some(first) = thrum_test_support::gpu_on(test, &first) else {
            return;
        };
        let Some(second) = thrum_test_support::gpu_on(test, &second) else {
            return;
        };
        let (capabilities, queue) = gpu(&first, 7).await;
        let mut host = host(&capabilities, &queue, Policy::default()).await;
        let texture = drawable(&host, [64, 64]);
        play(&mut host, &texture, 1);
        let before = host.creation_report();
        // The other instance's first device aliases the host's under wgpu's
        // per-instance device identity.
        let (other, _other_queue) = gpu(&second, 7).await;
        assert!(
            **other.site() == host.device,
            "the control needs devices wgpu calls equal"
        );
        // Unregistered: a raw handle of it, unscoped and inside a host region.
        let unregistered = DeviceSite::untracked(wgpu::Device::clone(other.site()));
        let unscoped = lazy_pipeline(&unregistered);
        let region = host
            .creations
            .region(CreationPhase::Transition, "host-only");
        let scoped = lazy_pipeline(&unregistered);
        // Its captured site has a ledger of its own, which no host reads.
        let captured = lazy_pipeline(other.site());
        drop(region);
        play(&mut host, &texture, 1);
        let after = host.creation_report();
        assert_eq!(after.violations, 0, "{after}");
        assert_eq!(after.pipelines, before.pipelines, "{after}");
        drop((unscoped, scoped, captured));
    });
}

#[test]
fn two_registered_same_id_devices_on_one_thread_keep_their_own_events() {
    pollster::block_on(async {
        let first = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
        let second = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
        let test = "two_registered_same_id_devices_on_one_thread_keep_their_own_events";
        let Some(first) = thrum_test_support::gpu_on(test, &first) else {
            return;
        };
        let Some(second) = thrum_test_support::gpu_on(test, &second) else {
            return;
        };
        let (a_capabilities, a_queue) = gpu(&first, 7).await;
        let (b_capabilities, b_queue) = gpu(&second, 7).await;
        let mut a = host(&a_capabilities, &a_queue, Policy::default()).await;
        let mut b = host(&b_capabilities, &b_queue, Policy::default()).await;
        assert!(
            a.device == b.device,
            "the control needs devices wgpu calls equal"
        );
        let (a_site, b_site) = (site(&a), site(&b));
        let a_texture = drawable(&a, [64, 64]);
        let b_texture = drawable(&b, [64, 64]);
        play(&mut a, &a_texture, 1);
        play(&mut b, &b_texture, 1);
        let a_built = a.creation_report().pipelines;
        // Interleaved on this thread: B inside A's region is B's unscoped
        // creation; A's own unscoped creation is A's; B's scoped one is B's.
        let a_region = a.creations.region(CreationPhase::Transition, "a-region");
        let b_in_a = lazy_pipeline(&b_site);
        drop(a_region);
        let a_unscoped = lazy_pipeline(&a_site);
        let b_region = b.creations.region(CreationPhase::Transition, "b-region");
        let b_scoped = lazy_pipeline(&b_site);
        drop(b_region);
        play(&mut a, &a_texture, 1);
        play(&mut b, &b_texture, 1);
        let a_report = a.creation_report();
        let b_report = b.creation_report();
        assert_eq!(a_report.violations, 1, "{a_report}");
        assert_eq!(b_report.violations, 1, "{b_report}");
        let a_new: Vec<_> = a_report
            .pipelines
            .iter()
            .filter(|row| !a_built.contains(row))
            .collect();
        assert_eq!(a_new.len(), 1, "{a_report}");
        assert_eq!(
            (a_new[0].phase, a_new[0].label, a_new[0].compute),
            (CreationPhase::Play, "unscoped", 1)
        );
        assert!(
            pipeline_row(&a_report.pipelines, "a-region").is_none(),
            "{a_report}"
        );
        let b_unscoped = pipeline_row(&b_report.pipelines, "unscoped").expect("b unscoped");
        assert_eq!(
            (b_unscoped.phase, b_unscoped.compute),
            (CreationPhase::Play, 1)
        );
        let b_row = pipeline_row(&b_report.pipelines, "b-region").expect("b scoped");
        assert_eq!((b_row.phase, b_row.compute), (CreationPhase::Transition, 1));
        drop((b_in_a, a_unscoped, b_scoped));
    });
}

#[test]
fn a_detached_preparation_overlapping_play_separates_its_build_from_an_unscoped_create() {
    pollster::block_on(async {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
        let Some(test_gpu) = thrum_test_support::gpu_on(
            "a_detached_preparation_overlapping_play_separates_its_build_from_an_unscoped_create",
            &instance,
        ) else {
            return;
        };
        let (capabilities, queue) = gpu(&test_gpu, 7).await;
        let mut host = host(&capabilities, &queue, Policy::default()).await;
        let texture = drawable(&host, [64, 64]);
        let detached = host.creations.detach();
        let worker_site = site(&host);
        let (opened, wait_opened) = std::sync::mpsc::channel();
        let (release, wait_release) = std::sync::mpsc::channel::<()>();
        let preparer = std::thread::Builder::new()
            .name("preparer".to_owned())
            .spawn(move || {
                let region = detached.region(CreationPhase::Transition, "overlap");
                opened.send(()).expect("opened");
                wait_release.recv().expect("release");
                // A legitimate scoped build on the preparer, after the host's
                // creation and frame below, inside the same region.
                let built = lazy_pipeline(&worker_site);
                drop(region);
                built
            })
            .expect("spawn");
        wait_opened.recv().expect("region open");
        // An illicit unscoped creation on the host thread while the preparer's
        // region is open, then a frame, all before the preparer builds.
        let illicit = lazy_pipeline(&site(&host));
        play(&mut host, &texture, 1);
        release.send(()).expect("release");
        let built = preparer.join().expect("join");
        play(&mut host, &texture, 1);
        flush(&host);
        let report = host.creation_report();
        assert_eq!(report.violations, 1, "{report}");
        let violation = &report.first_violations[0];
        assert_eq!(
            (violation.thread.as_str(), violation.after_frame),
            (this_thread().as_str(), 0)
        );
        let scoped = pipeline_row(&report.pipelines, "overlap").expect("scoped build");
        assert_eq!(
            (scoped.phase, scoped.thread.as_str(), scoped.compute),
            (CreationPhase::Transition, "preparer", 1),
            "{report}"
        );
        let unscoped = pipeline_row(&report.pipelines, "unscoped").expect("unscoped event");
        assert_eq!(
            (unscoped.phase, unscoped.thread.as_str(), unscoped.compute),
            (CreationPhase::Play, this_thread().as_str(), 1),
            "{report}"
        );
        // The live-delta diagnostic cannot separate them: both are unattributed.
        assert!(
            report
                .rows
                .iter()
                .filter(|row| row.phase != CreationPhase::Build)
                .filter(|row| row.counts.compute_pipelines != 0)
                .all(|row| row.unattributed == row.windows),
            "{report}"
        );
        drop((illicit, built));
    });
}

#[test]
fn a_replacement_device_starts_its_own_ledger_and_retires_the_old_one() {
    pollster::block_on(async {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
        let Some(test_gpu) = thrum_test_support::gpu_on(
            "a_replacement_device_starts_its_own_ledger_and_retires_the_old_one",
            &instance,
        ) else {
            return;
        };
        let (first, queue) = gpu(&test_gpu, 7).await;
        let mut host = host(&first, &queue, Policy::default()).await;
        let texture = drawable(&host, [64, 64]);
        play(&mut host, &texture, 2);
        let old_events = host.creation_report().pipelines;
        let inputs = host.device_prepare_inputs().expect("inputs");
        let (second, second_queue) = gpu(&test_gpu.fresh_adapter(), 8).await;
        let mut candidate = inputs
            .prepare(&second, &second_queue, Some(surface()))
            .await
            .expect("candidate");
        candidate.resize_surface([96, 48]).expect("refit");
        host.publish_device(&mut candidate).expect("publish");
        let retired = host.retired_creation_report().expect("retired").clone();
        assert_eq!((retired.generation, retired.frames), (7, 2));
        assert_eq!(retired.violations, 0);
        assert_eq!(
            retired.pipelines, old_events,
            "the replacement's build never reached generation 7"
        );
        let report = host.creation_report();
        assert_eq!(report.generation, 8);
        assert!(report.ready);
        assert_eq!(report.instrumentation, Instrumentation::Counted, "{report}");
        assert!(
            report
                .pipelines
                .iter()
                .all(|row| row.phase == CreationPhase::Recovery && row.label != "unscoped"),
            "{report}"
        );
        assert!(
            pipeline_row(&report.pipelines, "device").is_some(),
            "{report}"
        );
        let texture = drawable(&host, [96, 48]);
        play(&mut host, &texture, 3);
        let report = host.creation_report();
        assert_eq!((report.frames, report.violations), (3, 0), "{report}");
    });
}

/// The frame path's cost with the diagnostic on: one relaxed atomic add.
/// Run with `--ignored --nocapture` in release.
#[test]
#[ignore = "measurement; run in release"]
fn measure_the_per_frame_ledger_cost() {
    pollster::block_on(async {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
        let Some(test_gpu) =
            thrum_test_support::gpu_on("measure_the_per_frame_ledger_cost", &instance)
        else {
            return;
        };
        let (capabilities, queue) = gpu(&test_gpu, 7).await;
        let host = host(&capabilities, &queue, Policy::default()).await;
        let mut runs = Vec::new();
        for _ in 0..9 {
            let start = Instant::now();
            for _ in 0..100_000 {
                host.creations.frame();
            }
            runs.push(start.elapsed().as_nanos() as f64 / 100_000.0);
        }
        runs.sort_by(f64::total_cmp);
        println!(
            "ledger frame(): min {:.1} ns, p50 {:.1} ns, max {:.1} ns per call",
            runs[0], runs[4], runs[8]
        );
    });
}

type Compiles =
    std::sync::Arc<std::sync::Mutex<Vec<std::thread::JoinHandle<crate::runtime::ComputePipeline>>>>;

/// A contribution shaped like the cooked one: it builds a pipeline through
/// `SceneSurface::device` in every rebuild, and after a device or surface
/// replacement restores on a compile thread under `"material-restore"`.
struct Compiling {
    rebuilds: usize,
    built: Vec<crate::runtime::ComputePipeline>,
    compiles: Compiles,
}

/// One compile on a `thrum-cooked-material` thread, declared as the cooked
/// material compile queue declares it, or not at all.
fn compile_thread(
    site: DeviceSite,
    label: Option<&'static str>,
) -> std::thread::JoinHandle<crate::runtime::ComputePipeline> {
    std::thread::Builder::new()
        .name("thrum-cooked-material".to_owned())
        .spawn(move || {
            let region = label.map(|label| site.transition(label));
            let pipeline = lazy_pipeline(&site);
            drop(region);
            pipeline
        })
        .expect("spawn compile")
}

impl crate::contribution::SceneContribution for Compiling {
    fn passes(&self) -> crate::contribution::ContributionPasses {
        crate::contribution::ContributionPasses::default()
    }
    fn rebuild(
        &mut self,
        surface: &crate::contribution::SceneSurface<'_>,
    ) -> Result<(), crate::runtime::FrameError> {
        self.rebuilds += 1;
        self.built.push(lazy_pipeline(surface.device));
        if self.rebuilds > 1 {
            let restore = compile_thread(surface.device.clone(), Some("material-restore"));
            self.compiles.lock().expect("compiles").push(restore);
        }
        Ok(())
    }
    fn encode_upload(
        &mut self,
        _: &mut wgpu::CommandEncoder,
        _: &crate::contribution::ContributionFrame,
    ) {
    }
}

fn join(compiles: &Compiles) -> Vec<crate::runtime::ComputePipeline> {
    let handles = std::mem::take(&mut *compiles.lock().expect("compiles"));
    handles
        .into_iter()
        .map(|handle| handle.join().expect("compile"))
        .collect()
}

#[test]
fn contribution_rebuilds_and_compile_thread_reloads_and_restores_are_declared() {
    pollster::block_on(async {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
        let Some(test_gpu) = thrum_test_support::gpu_on(
            "contribution_rebuilds_and_compile_thread_reloads_and_restores_are_declared",
            &instance,
        ) else {
            return;
        };
        let (first, queue) = gpu(&test_gpu, 7).await;
        let mut host = host(&first, &queue, Policy::default()).await;
        let compiles = Compiles::default();
        host.set_scene_contribution(Box::new(Compiling {
            rebuilds: 0,
            built: Vec::new(),
            compiles: std::sync::Arc::clone(&compiles),
        }))
        .expect("attach");
        let texture = drawable(&host, [64, 64]);
        play(&mut host, &texture, 2);
        // A reload during play, on the compile thread, declared there.
        let reloaded = compile_thread(site(&host), Some("material-reload"))
            .join()
            .expect("reload");
        play(&mut host, &texture, 1);
        let report = host.creation_report();
        assert_eq!(report.violations, 0, "{report}");
        let attach = pipeline_row(&report.pipelines, "contribution").expect("attach");
        assert_eq!(
            (attach.phase, attach.compute),
            (CreationPhase::Transition, 1)
        );
        let reload = pipeline_row(&report.pipelines, "material-reload").expect("reload");
        assert_eq!(
            (reload.phase, reload.thread.as_str(), reload.compute),
            (CreationPhase::Transition, "thrum-cooked-material", 1)
        );
        // The same compile undeclared is a play violation on that thread.
        let undeclared = compile_thread(site(&host), None).join().expect("compile");
        play(&mut host, &texture, 1);
        let report = host.creation_report();
        assert_eq!(report.violations, 1, "{report}");
        assert_eq!(report.first_violations[0].thread, "thrum-cooked-material");

        // A failed replacement attempt's ledger never receives the host's events.
        let (failed, _failed_queue) = gpu(&test_gpu.fresh_adapter(), 9).await;
        let inputs = host.device_prepare_inputs().expect("inputs");
        let (second, second_queue) = gpu(&test_gpu.fresh_adapter(), 8).await;
        let mut candidate = inputs
            .prepare(&second, &second_queue, Some(surface()))
            .await
            .expect("candidate");
        candidate.resize_surface([96, 48]).expect("refit");
        host.publish_device(&mut candidate).expect("publish");
        let restored = join(&compiles);
        assert_eq!(restored.len(), 1, "one restore per replacement");
        let texture = drawable(&host, [96, 48]);
        play(&mut host, &texture, 2);
        let report = host.creation_report();
        assert_eq!((report.generation, report.violations), (8, 0), "{report}");
        let rebuild = pipeline_row(&report.pipelines, "publish-device").expect("rebuild");
        assert_eq!(
            (rebuild.phase, rebuild.compute),
            (CreationPhase::Recovery, 1)
        );
        let restore = pipeline_row(&report.pipelines, "material-restore").expect("restore");
        assert_eq!(
            (restore.phase, restore.thread.as_str(), restore.compute),
            (CreationPhase::Transition, "thrum-cooked-material", 1)
        );
        // A contribution held by the app and attached right after publication is
        // a declared transition on the new generation.
        host.set_scene_contribution(Box::new(Compiling {
            rebuilds: 0,
            built: Vec::new(),
            compiles: std::sync::Arc::clone(&compiles),
        }))
        .expect("attach after publish");
        play(&mut host, &texture, 1);
        let report = host.creation_report();
        assert_eq!((report.generation, report.violations), (8, 0), "{report}");
        let attach = pipeline_row(&report.pipelines, "contribution").expect("attach");
        assert_eq!(
            (attach.phase, attach.compute),
            (CreationPhase::Transition, 1)
        );
        let retired = host.retired_creation_report().expect("retired");
        assert!(
            pipeline_row(&retired.pipelines, "material-restore").is_none(),
            "{retired}"
        );
        assert_eq!(retired.violations, 1, "{retired}");
        let unused = failed.site().ledger().report();
        assert!(
            unused.pipelines.is_empty() && unused.violations == 0,
            "{unused}"
        );
        drop((reloaded, undeclared, restored));
    });
}

#[test]
fn chart_cadence_gpu_host_tiers_reuse_the_atmosphere_resources() {
    use crate::governor::{DisplayRecord, ThermalState};
    use crate::synthetic::RenderScale;

    let Some(test_gpu) =
        thrum_test_support::gpu("chart cadence tier creations", Some(wgpu::Backend::Metal))
    else {
        return;
    };
    pollster::block_on(async {
        let (caps, queue) = gpu(&test_gpu, 7).await;
        let source = crate::extract::SourceTick {
            epoch: 5,
            tick: 0,
            timeline: 3,
        };
        let mut scene = crate::synthetic::SyntheticScene::grid(1).unwrap();
        scene.view = scene.view.with_reconstruction(true);
        scene.sun_shadows = false;
        let mut host = crate::runtime::FrameHost::new(
            &caps,
            &queue,
            crate::runtime::FrameConfig {
                render_extent: [64, 64],
                surface: Some(surface()),
            },
            super::StaticWorld {
                authority: source,
                publication: source,
            },
            Policy {
                atmosphere: true,
                reconstruction: true,
                ..Policy::default()
            },
            scene,
            0.125,
        )
        .await
        .unwrap();
        let quality = |host: &Host, name: &str| {
            host.quality_knobs()
                .iter()
                .find(|knob| knob.name == name)
                .expect("registered atmosphere knob")
                .value
        };
        assert_eq!(quality(&host, "atmosphere.chart cadence"), 1);
        assert_eq!(quality(&host, "atmosphere.aerial cadence"), 1);
        // The filter is a maker's choice with or without the governor.
        assert!(
            host.set_quality_knob("atmosphere.chart cadence", 4)
                .is_err()
        );
        host.set_quality_knob("atmosphere.reflection filter", 0)
            .unwrap();
        host.set_render_scale(RenderScale::Half).unwrap();
        let display = DisplayRecord {
            interval: Duration::from_secs(1),
            thermal: ThermalState::Nominal,
        };
        assert!(host.enable_governor(display));
        let texture = drawable(&host, [64, 64]);
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        let output = crate::runtime::SurfaceOutput {
            view: &view,
            extent: [64, 64],
        };
        host.governor_display_tick(Duration::ZERO, 1);
        assert!(host.drive(Duration::ZERO, Some(&output)).unwrap().submitted);
        retire(&mut host);
        flush(&host);
        host.governor_present_called();
        let report = host.creation_report();
        let baseline = report.phase(CreationPhase::Play);
        assert_eq!(report.instrumentation, Instrumentation::Counted);
        assert_eq!(quality(&host, "atmosphere.chart cadence"), 4);
        assert_eq!(quality(&host, "atmosphere.aerial cadence"), 1);

        for (at, thermal, chart, aerial) in [
            (25, ThermalState::Fair, 6, 2),
            (45, ThermalState::Serious, 8, 4),
        ] {
            host.governor_display(DisplayRecord { thermal, ..display }, false);
            assert!(
                host.drive(Duration::from_millis(at), Some(&output))
                    .unwrap()
                    .submitted
            );
            retire(&mut host);
            host.governor_present_called();
            assert_eq!(quality(&host, "atmosphere.chart cadence"), chart);
            assert_eq!(quality(&host, "atmosphere.aerial cadence"), aerial);
            assert_eq!(quality(&host, "atmosphere.reflection filter"), 0);
            flush(&host);
            let after = host.creation_report();
            let counts = after.phase(CreationPhase::Play);
            assert_eq!(counts.textures, baseline.textures);
            assert_eq!(counts.texture_views, baseline.texture_views);
            assert_eq!(counts.bind_groups, baseline.bind_groups);
            assert_eq!(after.pipelines, report.pipelines);
            assert_eq!(after.violations, 0);
        }
    });
}

#[test]
fn chart_cadence_gpu_public_source_cut_refreshes_charts_and_phase_edit_does_not() {
    use crate::governor::{DisplayRecord, ThermalState};
    use crate::pass_key::AtmosphereStage;
    use crate::synthetic::RenderScale;

    let Some(test_gpu) = thrum_test_support::gpu("chart source cut", Some(wgpu::Backend::Metal))
    else {
        return;
    };
    pollster::block_on(async {
        let (caps, queue) = gpu(&test_gpu, 7).await;
        let mut host = host(
            &caps,
            &queue,
            Policy {
                atmosphere: true,
                reconstruction: true,
                chart_sun_step: Some(0),
                ..Policy::default()
            },
        )
        .await;
        host.set_render_scale(RenderScale::Half).unwrap();
        assert!(host.enable_governor(DisplayRecord {
            interval: Duration::from_secs(1),
            thermal: ThermalState::Nominal,
        }));
        let texture = drawable(&host, [64, 64]);
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        let output = crate::runtime::SurfaceOutput {
            view: &view,
            extent: [64, 64],
        };
        let mut tick = 0;
        let mut submit = |host: &mut Host| {
            tick += 1;
            let now = Duration::from_millis(tick * 8);
            host.governor_display_tick(now, tick);
            assert!(host.drive(now, Some(&output)).unwrap().submitted);
            host.device
                .poll(wgpu::PollType::Wait {
                    submission_index: None,
                    timeout: Some(Duration::from_secs(5)),
                })
                .unwrap();
            let sample = thrum_test_support::wait::until(
                "chart frame did not retire",
                Duration::from_secs(5),
                || host.poll_completed().unwrap(),
            );
            host.governor_present_called();
            let quality = sample.governor.expect("governed chart record");
            let timings = sample.gpu_pass_ns.expect("Metal chart timings");
            let stages = timings
                .passes()
                .iter()
                .filter(|pass| {
                    pass.name.as_ref() == AtmosphereStage::SkyView.name()
                        || pass.name.as_ref() == AtmosphereStage::Diffuse.name()
                        || pass.name.starts_with("atmosphere reflection mip ")
                })
                .count();
            (quality.chart_update, quality.chart_position, stages)
        };
        submit(&mut host);
        host.set_quality_knob("atmosphere.chart cadence", 8)
            .unwrap();
        assert_eq!(submit(&mut host), (None, None, 0));
        host.source_mut().camera = 200.0;
        assert_eq!(submit(&mut host), (Some("camera cut"), None, 9));
        host.continuous_source_mut().chart_sun_step = Some(1);
        assert_eq!(submit(&mut host), (None, Some((8, 0)), 2));
        host.phase_source_mut().chart_sun_step = Some(2);
        assert_eq!(submit(&mut host), (None, Some((8, 1)), 1));
    });
}
