use std::time::{Duration, Instant};

use thrum_app::offscreen::Offscreen;
use thrum_render::capabilities::{DeviceRecipe, OpenedDevice};

use super::{Hosted, wait_frames};

pub(super) fn run(game: Hosted, extent: [u32; 2]) -> Result<(), Box<dyn std::error::Error>> {
    let mut descriptor = wgpu::InstanceDescriptor::new_without_display_handle();
    descriptor.backends = wgpu::Backends::METAL;
    let instance = wgpu::Instance::new(descriptor);
    let OpenedDevice {
        device,
        queue,
        capabilities,
        ..
    } = pollster::block_on(DeviceRecipe::default().open(&instance, None))?;
    let rate = u64::from(game.rate());
    let mut output = Offscreen::new(game, &device, &capabilities, &queue, extent)?;
    let step = Duration::from_nanos(1_000_000_000_u64.div_ceil(rate));
    let mut elapsed = Duration::ZERO;
    while output.host().world().dev_attached() {
        output.step_at(elapsed)?;
        wait_frames(&mut output)?;
        if output.host().world().paused() {
            let waited = Instant::now();
            output
                .host()
                .world()
                .wait_for_dev_input(Duration::from_millis(12))?;
            // A paused game's screen clock runs, as a window's does, so screen effects and a
            // shader's thrum.time stay live in a pause. No tick is taken while paused.
            elapsed += waited.elapsed();
        } else {
            // Fixed virtual opportunities, independent of how fast the GPU retires.
            elapsed += step;
            #[cfg(feature = "multiplayer")]
            if output.host().world().in_match() {
                std::thread::sleep(step);
            }
        }
    }
    Ok(())
}
