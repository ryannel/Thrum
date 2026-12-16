//! Exercise the same detached preparation the native application requests.
//! The existing open-sea overlay and mirrored river probes also call grow.
#[cfg(target_os = "macos")]
use crate::support::Fixture;
#[cfg(target_os = "macos")]
use std::sync::{Arc, Mutex, atomic::AtomicBool};
#[cfg(target_os = "macos")]
use thrum_render::{runtime::ExtentRequest, synthetic::RenderScale};

#[cfg(target_os = "macos")]
pub(super) fn grow(f: &mut Fixture, start: f64, lens: bool, overlay: bool) {
    let [x, y] = f.extent;
    let extent = [x + 96, y + 54];
    let request = ExtentRequest {
        extent,
        output_scale: RenderScale::Native,
        output_scale_forced: false,
        backing_scale: 2_f64.to_bits(),
        format: f.output.format(),
        device: 1,
    };
    let before = f.report.lock().expect("report").resources.clone();
    let inputs = f
        .host
        .extent_prepare_request(request)
        .expect("detached water resize");
    let build = std::thread::spawn(move || inputs.build(&AtomicBool::new(false)));
    f.frame_without_timings(start);
    let next = build
        .join()
        .expect("worker")
        .expect("build resized scene")
        .expect("not cancelled");
    assert_eq!(f.report.lock().expect("report").resources, before);
    assert!(f.host.publish_extent(next));
    f.extent = extent;
    f.output = f.device.create_texture(&wgpu::TextureDescriptor {
        label: Some("resized water test"),
        size: wgpu::Extent3d {
            width: extent[0],
            height: extent[1],
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: request.format,
        usage: f.output.usage(),
        view_formats: &[],
    });
    let pixels = u64::from(extent[0]) * u64::from(extent[1]);
    for i in [1, 2] {
        let sample = f.frame_without_timings(start + f64::from(i) * 0.016_666_667);
        let r = f.report.lock().expect("submitted dimensions");
        let bytes = |name: &str| r.resources.iter().find(|(k, _)| k == name).map(|(_, n)| *n);
        if overlay {
            assert_eq!(bytes("water overlay depth"), Some(4 * pixels));
        }
        if lens {
            assert!(bytes("water lens coverage history").is_some_and(|n| n >= 8 * pixels));
            assert_eq!(r.lens_history_valid, Some(i == 2));
        }
        assert_eq!(sample.render_extent, extent);
    }
}

thrum_test_support::macos_gpu_test! {
fn a_growing_lens_does_not_restart_the_launch_or_its_query_pages(){
    use water_scene::{floating::{build_wake,WakeDemo}, island::Wind};
    let Some(gpu)=thrum_test_support::gpu("window grow with a wake",Some(wgpu::Backend::Metal)) else{return;};
    let scene=build_wake(Wind::Calm,false,6.0,0.0,WakeDemo::default()).expect("launch");
    let count=scene.bodies().len();
    let trace=Arc::new(Mutex::new(Vec::new()));
    let output=Arc::clone(&trace);
    scene.observe_steps(move |body|{
        output.lock().expect("body receipt").push((body.tick,body.id,body.gpu_points));
    });
    let mut f=Fixture::portable_from_game(&gpu,[192,108],scene.game,scene.report);
    for i in 0..14{f.frame_without_timings(f64::from(i)*0.016_666_667);}
    let before=scene.mailbox.stats();
    let offset=trace.lock().expect("queries").len();
    grow(&mut f,14.*0.016_666_667,true,false);
    for i in 17..21{f.frame_without_timings(f64::from(i)*0.016_666_667);}
    let after=scene.mailbox.stats();
    assert!(after.dispatches>before.dispatches);
    assert_eq!(after.unavailable,before.unavailable);
    assert_eq!(after.blocking_reads,0);
    let trace=trace.lock().expect("queries");
    let steady=&trace[offset..];
    assert_eq!(steady.len(), 7 * count);
    for (tick,id,n) in steady{
        assert!(*n>0,"body {id} had no submitted answer at {tick}");
    }
}
}
