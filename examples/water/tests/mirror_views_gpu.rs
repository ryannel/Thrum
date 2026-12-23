//! WATERS' secondary view requests through the actual water contribution on Metal.
#[cfg(target_os = "macos")]
use crate::support;
#[cfg(target_os = "macos")]
use crate::support::mirrors;

thrum_test_support::macos_gpu_test! {
fn two_viewports_draw_and_keep_level_identity() {
    let Some(gpu) = thrum_test_support::gpu("water mirror view selection", Some(wgpu::Backend::Metal)) else { return };
    let (mut rig, report, _) = mirrors::fixture(&gpu, true);
    for extent in [50, 25] {
        rig.host.set_quality_knob("water.mirror_view_extent", extent).expect("mirror extent");
        rig.frame();
        let draws = report.lock().expect("water report").submitted_mirrors.expect("prepared mirrors");
        let size = if extent == 50 { [80, 45] } else { [40, 23] };
        let levels = draws.map(|view| {
            let view = view.expect("two levels in view");
            assert_eq!(view.extent, size);
            view.level
        });
        assert!(levels.contains(&0.0) && levels.contains(&4.0), "{levels:?}");
    }
    let view = support::optics::camera([19.0, 21.0, -6.0], [20.0, 5.0, 1.0], 0.8, 1.0 / 2048.0);
    rig.host.continuous_source_mut().view = view;
    rig.frame();
    let draws = report.lock().expect("water report").submitted_mirrors.expect("prepared mirrors");
    assert!(draws.iter().flatten().any(|draw| draw.level.to_bits() == 8.0_f32.to_bits()), "{draws:?}");
}
}
