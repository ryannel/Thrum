//! The engine's own shader files, followed by the window and the offscreen hosts of a build with
//! the `live-shaders` feature. [`thrum_render::live_shaders`] does the work.

use std::{path::PathBuf, sync::LazyLock};

use thrum_render::{
    capabilities::{DeviceRecipe, HardwareRequest, OpenedDevice},
    live_shaders,
    present::SurfaceProfile,
    runtime::{FrameError, FrameHost, FrameWorld, SceneSource},
};

use crate::{
    file_watch::{FileWatch, Kinds, TICK},
    offscreen::thread_policy::{INTERACTIVE, class, set_class},
};

/// The instance of every replacement device, whose own devices never compare equal.
static INSTANCE: LazyLock<wgpu::Instance> = LazyLock::new(|| {
    let mut descriptor = wgpu::InstanceDescriptor::new_without_display_handle();
    descriptor.backends = wgpu::Backends::METAL;
    wgpu::Instance::new(descriptor)
});

/// Read the shader files as the program starts, before anything slow: a save from here on is shown.
pub(crate) fn read() {
    drop(files(&[]));
}

/// The files to watch, without the game's `own`, which it reloads itself.
pub(crate) fn files(own: &[PathBuf]) -> impl Iterator<Item = (PathBuf, Kinds)> + use<> {
    live_shaders::before_compiling(hurry);
    live_shaders::watch(own)
        .into_iter()
        .map(|path| (path, Kinds::SHADERS))
}

/// Someone waits for the compiler. macOS runs it for each caller at the caller's class, and at the
/// class a new thread has, a build elsewhere on the Mac holds up one shader for seconds.
fn hurry() {
    if class() < INTERACTIVE {
        // Refused, the save only takes longer.
        drop(set_class(INTERACTIVE));
    }
}

/// Follow the files for a host without a window, reloading each save. None when the program runs
/// away from its checkout, or for a trial.
#[expect(
    clippy::print_stderr,
    reason = "the person editing files is told that saves will not reload"
)]
pub(crate) fn follow(own: &[PathBuf]) -> Option<FileWatch> {
    let wake = Box::new(|_| drop(reload("engine shaders")));
    FileWatch::start(files(own).collect(), TICK, wake).unwrap_or_else(|error| {
        eprintln!("cannot watch the engine's shaders: {error}");
        None
    })
}

/// Bring the running shaders up to a save and say what became of it. The next frame shows it.
/// Takes as long as the compiler does, so call it away from the threads that draw and take input.
#[expect(
    clippy::print_stderr,
    reason = "a saved shader's outcome is reported to the person editing the file"
)]
pub(crate) fn reload(name: &str) -> String {
    let said = match live_shaders::reload() {
        None => return String::new(),
        Some(Ok(reloaded)) => reloaded.to_string(),
        Some(Err(error)) => format!("{error}; the picture keeps the last good shaders"),
    };
    eprintln!("{name}: {said}");
    said
}

/// Give `host` a new graphics device, which makes everything on it again from the saved shaders.
/// The world, camera and controls stay in the host. `None` when nothing asked for it.
///
/// # Errors
/// The device could not be opened, or the scene not prepared on it. The host keeps the old one.
pub(crate) fn remake<W: FrameWorld, V: SceneSource<W::Page>>(
    host: &mut FrameHost<W, V>,
    hardware: &[HardwareRequest],
    surface: Option<SurfaceProfile>,
) -> Result<Option<OpenedDevice>, FrameError> {
    if !live_shaders::take_remake() {
        return Ok(None);
    }
    let current = host.device_capabilities();
    let generation = current.generation() + 1;
    let preferred = current.recipe().ok();
    let open = || {
        pollster::block_on(
            DeviceRecipe {
                generation,
                hardware,
                ..DeviceRecipe::default()
            }
            .open(&INSTANCE, None),
        )
        .map_err(|error| {
            FrameError::DeviceLost(format!("no device for the saved shaders: {error}"))
        })
    };
    let mut opened = open()?;
    // Devices of two instances can compare equal. The first one stays open here, so the second
    // cannot be equal too.
    if current.matches(&opened.device) {
        let equal = std::mem::replace(&mut opened, open()?);
        drop(equal);
    }
    if let Some(recipe) = preferred {
        opened.capabilities = opened.capabilities.with_preferred_recipe(recipe);
    }
    let inputs = host.device_prepare_inputs()?;
    let mut prepared =
        pollster::block_on(inputs.prepare(&opened.capabilities, &opened.queue, surface))?;
    host.publish_device(&mut prepared)?;
    Ok(Some(opened))
}
