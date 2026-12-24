use std::time::{Duration, Instant};

use thrum_app::offscreen::{Offscreen, open_device};
use thrum_render::capabilities::OpenedDevice;

use super::{Hosted, wait_frames};

pub(super) fn run(
    game: Hosted,
    extent: [u32; 2],
    density: Option<f64>,
) -> Result<(), Box<dyn std::error::Error>> {
    let OpenedDevice {
        device,
        queue,
        capabilities,
        ..
    } = pollster::block_on(open_device(&game))?;
    let rate = u64::from(game.rate());
    let mut output = Offscreen::new(game.offscreen(), &device, &capabilities, &queue, extent)?;
    super::at_density(&mut output, extent, density)?;
    let step = Duration::from_nanos(1_000_000_000_u64.div_ceil(rate));
    let mut elapsed = Duration::ZERO;
    while output.host().world().dev_attached() {
        output.step_at(elapsed)?;
        wait_frames(&mut output)?;
        let asked = output.host().world().asked_pixel();
        if let Some(asked) = asked {
            asked.answer(&mut output, elapsed)?;
        }
        if output.host().world().paused() && !output.host().world().tool_waits() {
            let waited = Instant::now();
            output
                .host()
                .world()
                .wait_for_dev_input(Duration::from_millis(12))?;
            // Keep host observations monotonic. Solo screen time comes only
            // from game ticks, independently of these input waits.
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
