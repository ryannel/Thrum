use std::time::Duration;

use thrum_app::offscreen::Offscreen;
use thrum_render::capabilities::{DeviceRecipe, OpenedDevice};

use super::{Hosted, wait_frames};

pub(super) fn run(game: Hosted) -> Result<(), Box<dyn std::error::Error>> {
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
    let mut output = Offscreen::new(game, &device, &capabilities, &queue, [960, 540])?;
    let mut elapsed = Duration::ZERO;
    while output.host().world().dev_attached() {
        output.step_at(elapsed)?;
        wait_frames(&mut output)?;
        if output.host().world().paused() {
            std::thread::sleep(Duration::from_millis(12));
        } else {
            // Fixed virtual opportunities, independent of how fast the GPU retires.
            elapsed += Duration::from_nanos(1_000_000_000_u64.div_ceil(rate));
        }
    }
    Ok(())
}
