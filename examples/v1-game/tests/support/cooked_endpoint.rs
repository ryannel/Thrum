//! Guard render-only cooked warmup without changing the loader's readiness policy.

use std::sync::Mutex;

use thrum_asset_gpu::{
    AwaitDrawnError, CookedStats, Drawn, await_content, cooked_failure_baseline, cooked_progress,
};
use thrum_render::runtime::{FrameHost, FrameWorld, SceneSource};
use thrum_test_support::progress::Pending;

/// Retire each endpoint submission before probing the wanted generation again.
/// A just-replaced device must draw once before its cooked stats can be trusted.
pub(crate) fn await_cooked_endpoint<W: FrameWorld, V: SceneSource<W::Page>>(
    host: &mut FrameHost<W, V>,
    stats: &Mutex<CookedStats>,
    generation: u64,
    refresh_device: bool,
) -> Result<u64, AwaitDrawnError> {
    let device_generation = host.device_capabilities().generation();
    let pending = Pending::new(
        "cooked endpoint warmup",
        format_args!(
            "cooked generation {generation}, device generation {device_generation}, tick {}",
            host.world().source().tick
        ),
    );
    let mut draw = || {
        let tick = host.world().source().tick;
        pending.observe(format_args!(
            "cooked generation {generation}, device generation {device_generation}, tick {tick}, recording endpoint"
        ));
        let submitted = host.render_once().map_err(AwaitDrawnError::Frame)?;
        pending.observe(format_args!(
            "cooked generation {generation}, device generation {device_generation}, tick {tick}, submission {submitted:?}"
        ));
        host.device_capabilities()
            .site()
            .poll(wgpu::PollType::Wait {
                submission_index: Some(submitted),
                timeout: None,
            })
            .map_err(|error| AwaitDrawnError::Device(format!("{error:?}")))?;
        Ok(())
    };
    if refresh_device {
        draw()?;
    }
    let failures = cooked_failure_baseline(stats)?;
    await_content(Drawn::Generation(generation), draw, || {
        cooked_progress(stats, failures)
    })
}
