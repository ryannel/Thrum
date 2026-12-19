//! Offscreen review capture of a sky scene: the same host and contribution as the window,
//! rendered once to a PNG without a surface, after the game's reload has reported. It makes no
//! presentation or timing claim.

use std::path::Path;
#[cfg(target_os = "macos")]
use std::{
    path::PathBuf,
    time::{Duration, Instant},
};

#[cfg(target_os = "macos")]
use thrum_render::{
    capabilities::{
        DeviceCapabilities, DeviceRecipe, HardwareFeature, HardwareLaunchError, HardwareRequest,
        OpenedDevice, Recipe,
    },
    runtime::FrameConfig,
};

#[cfg(target_os = "macos")]
use super::{ContentStatus, SkyGame};
#[cfg(target_os = "macos")]
use crate::Config;

/// Longest wait for the game's reload to report.
#[cfg(target_os = "macos")]
const RELOAD_WAIT: Duration = Duration::from_secs(30);

#[cfg(target_os = "macos")]
#[expect(
    clippy::print_stdout,
    reason = "the capture names the file it wrote for the reviewer"
)]
#[expect(
    clippy::print_stderr,
    reason = "capture failures are explained to the person who asked for them"
)]
pub(super) fn run(
    config: &Config,
    game: impl FnOnce() -> Result<SkyGame, super::SkyBuildError>,
    path: &Path,
) {
    match capture(config, game, path) {
        Ok([width, height]) => {
            println!(
                "{}: wrote {} ({width}x{height})",
                config.name,
                path.display()
            );
        }
        Err(error) => {
            eprintln!("{}: capture to {}: {error}", config.name, path.display());
            std::process::exit(1);
        }
    }
}

#[cfg(target_os = "macos")]
fn capture(
    config: &Config,
    game: impl FnOnce() -> Result<SkyGame, super::SkyBuildError>,
    path: &Path,
) -> Result<[u32; 2], String> {
    let mut game = game().map_err(|error| error.to_string())?;
    apply_params(config.name, &mut game)?;
    let (device, queue, capabilities) =
        pollster::block_on(headless_device_for(&game)).map_err(|error| error.to_string())?;
    let extent = config.window_size;
    let mut host = pollster::block_on(game.build_host(
        &capabilities,
        &queue,
        FrameConfig {
            render_extent: extent,
            surface: None,
        },
    ))
    .map_err(|error| error.to_string())?;
    wait_drawn(&mut game, &mut host)?;
    reload(config.name, &mut game, &mut host)?;
    let pixels = host.capture_pixels().map_err(|error| error.to_string())?;
    game.drain_completed(&mut host)
        .map_err(|error| error.to_string())?;
    drop(device);
    write_png(path, extent, &pixels)?;
    Ok(extent)
}

/// Draw frames until the game's content is drawn, through the one content wait
/// ([`thrum_asset_gpu::await_content`]): its deadline and failure policy, with the
/// kit's composed [`ContentStatus`] as the probe. A game without content returns at once.
#[cfg(target_os = "macos")]
pub(super) fn wait_drawn(
    game: &mut SkyGame,
    host: &mut thrum_render::runtime::FrameHost<super::StillWorld, super::SkyScene>,
) -> Result<(), String> {
    thrum_asset_gpu::await_content(
        thrum_asset_gpu::Drawn::Any,
        || thrum_asset_gpu::draw_endpoint(host),
        || {
            Ok(match game.poll_status() {
                // Nothing reports content, so there is nothing to wait for.
                None => thrum_asset_gpu::Progress::Drawn(0),
                Some(ContentStatus::Drawn(generation)) => {
                    thrum_asset_gpu::Progress::Drawn(generation)
                }
                Some(ContentStatus::Failed(error)) => {
                    thrum_asset_gpu::Progress::Failed(vec![error])
                }
                Some(ContentStatus::Loading) => thrum_asset_gpu::Progress::Waiting {
                    staged: None,
                    drawn: None,
                },
            })
        },
    )
    .map(drop)
    .map_err(|error| match error {
        thrum_asset_gpu::AwaitDrawnError::Deadline { .. } => {
            format!("{error}; check the asset store and the cooker's output")
        }
        error => error.to_string(),
    })
}

/// Draw the committed endpoint once and wait for the device to finish it, reading nothing back:
/// a frame boundary at which a prepared material or reload installs.
#[cfg(target_os = "macos")]
pub(super) fn draw(
    host: &mut thrum_render::runtime::FrameHost<super::StillWorld, super::SkyScene>,
) -> Result<(), String> {
    thrum_asset_gpu::draw_endpoint(host).map_err(|error| error.to_string())
}

/// Encode `pixels` and write them to `path`, creating its folder.
#[cfg(target_os = "macos")]
pub(super) fn write_png(path: &Path, extent: [u32; 2], pixels: &[u8]) -> Result<(), String> {
    let png = encode_png(extent, pixels)?;
    if let Some(folder) = path
        .parent()
        .filter(|folder| !folder.as_os_str().is_empty())
    {
        std::fs::create_dir_all(folder)
            .map_err(|error| format!("create {}: {error}", folder.display()))?;
    }
    std::fs::write(path, png).map_err(|error| format!("write: {error}"))
}

/// Apply `THRUM_PARAMS` as the window would at start; a capture refuses a file it cannot read.
#[cfg(target_os = "macos")]
#[expect(
    clippy::print_stderr,
    reason = "parameter diagnostics are for the person editing the file"
)]
fn apply_params(name: &str, game: &mut SkyGame) -> Result<(), String> {
    let Some(path) = std::env::var_os("THRUM_PARAMS").map(PathBuf::from) else {
        return Ok(());
    };
    let text = std::fs::read_to_string(&path)
        .map_err(|error| format!("parameter file {}: {error}", path.display()))?;
    let report = game
        .controls
        .apply_file(&text)
        .map_err(|error| format!("parameter file {}: {error}", path.display()))?;
    eprintln!("{name}: {}: {report}", path.display());
    for problem in &report.problems {
        eprintln!("  {problem}");
    }
    every_value_applied(&path, &report)
}

/// A capture shows the file's values or none: a refused entry would silently leave its default
/// in the picture, so it refuses the capture as a broken material does.
fn every_value_applied(path: &Path, report: &thrum_controls::FileReport) -> Result<(), String> {
    match report.problems.len() {
        0 => Ok(()),
        refused => Err(format!(
            "parameter file {} has {refused} refused {}, so the capture would not show the file; fix {} and capture again",
            path.display(),
            if refused == 1 { "entry" } else { "entries" },
            if refused == 1 { "it" } else { "them" },
        )),
    }
}

/// Run the game's reload once and render until it reports; a problem refuses the capture.
#[cfg(target_os = "macos")]
#[expect(
    clippy::print_stderr,
    reason = "the reload's outcome is reported to the person who asked for the capture"
)]
fn reload(
    name: &str,
    game: &mut SkyGame,
    host: &mut thrum_render::runtime::FrameHost<super::StillWorld, super::SkyScene>,
) -> Result<(), String> {
    let deadline = Instant::now() + RELOAD_WAIT;
    let Some((reload, report)) = game.reload.as_mut() else {
        return Ok(());
    };
    reload().map_err(|error| error.to_string())?;
    loop {
        // Each drawn frame is a boundary at which a prepared reload can draw.
        draw(host)?;
        if let Some(first) = report().into_iter().next() {
            let line = first.map_err(|error| error.to_string())?;
            eprintln!("{name}: {line}");
            return Ok(());
        }
        if Instant::now() >= deadline {
            return Err(format!(
                "the game's reload did not report within {} s",
                RELOAD_WAIT.as_secs()
            ));
        }
        std::thread::sleep(Duration::from_millis(2));
    }
}

/// Open the native sky kit's headless Metal device with its content and timing features.
///
/// # Errors
/// Returns the adapter or device initialization error.
#[cfg(target_os = "macos")]
pub async fn headless_device()
-> Result<(wgpu::Device, wgpu::Queue, DeviceCapabilities), HeadlessDeviceError> {
    open_headless(&[], &[]).await
}

/// Open the headless Metal device for `game`: [`headless_device`], plus the optional ray
/// queries and Apple tile preference a traced ambient occlusion request asks for, the same
/// device the game's window opens.
///
/// # Errors
/// Returns the adapter or device initialization error.
#[cfg(target_os = "macos")]
pub async fn headless_device_for(
    game: &SkyGame,
) -> Result<(wgpu::Device, wgpu::Queue, DeviceCapabilities), HeadlessDeviceError> {
    use crate::Game;
    open_headless(game.hardware_requests(), game.prefer_apple_tile_with()).await
}

#[cfg(target_os = "macos")]
async fn open_headless(
    hardware: &[HardwareRequest],
    prefer_apple_tile_with: &[HardwareFeature],
) -> Result<(wgpu::Device, wgpu::Queue, DeviceCapabilities), HeadlessDeviceError> {
    let mut descriptor = wgpu::InstanceDescriptor::new_without_display_handle();
    descriptor.backends = wgpu::Backends::METAL;
    let instance = wgpu::Instance::new(descriptor);
    let OpenedDevice {
        device,
        queue,
        mut capabilities,
        ..
    } = DeviceRecipe {
        hardware,
        ..DeviceRecipe::default()
    }
    .open(&instance, None)
    .await
    .map_err(|error| match error {
        HardwareLaunchError::Adapter(error) => HeadlessDeviceError::Adapter(error),
        HardwareLaunchError::Device { source, .. } => HeadlessDeviceError::Device(source),
        _ => unreachable!("the headless sky kit requests only optional registered hardware"),
    })?;
    if prefer_apple_tile_with
        .iter()
        .any(|&feature| capabilities.hardware_enabled(feature))
    {
        capabilities = capabilities.with_preferred_recipe(Recipe::AppleTile);
    }
    Ok((device, queue, capabilities))
}

/// Failure opening the sky kit's headless Metal device.
///
/// ```
/// use thrum_app::sky::HeadlessDeviceError;
///
/// fn describe(error: HeadlessDeviceError) -> String {
///     match error {
///         HeadlessDeviceError::Adapter(error) => format!("adapter: {error}"),
///         HeadlessDeviceError::Device(error) => format!("device: {error}"),
///     }
/// }
/// ```
#[cfg(target_os = "macos")]
#[derive(Debug)]
pub enum HeadlessDeviceError {
    /// No suitable Metal adapter could be opened.
    Adapter(wgpu::RequestAdapterError),
    /// The adapter could not create a device with the requested features.
    Device(wgpu::RequestDeviceError),
}

#[cfg(target_os = "macos")]
impl std::fmt::Display for HeadlessDeviceError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Adapter(error) => write!(f, "Metal adapter request failed ({error})"),
            Self::Device(error) => write!(f, "Metal device request failed ({error})"),
        }
    }
}

#[cfg(target_os = "macos")]
impl std::error::Error for HeadlessDeviceError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Adapter(error) => Some(error),
            Self::Device(error) => Some(error),
        }
    }
}

/// Encode tightly packed RGBA8 display pixels as an RGB PNG with stored (uncompressed)
/// deflate blocks: larger than a compressed file, but exact and dependency-free.
pub(super) fn encode_png(extent: [u32; 2], rgba: &[u8]) -> Result<Vec<u8>, String> {
    let [width, height] = extent;
    let row = width as usize * 4;
    if width == 0 || height == 0 || rgba.len() != row * height as usize {
        return Err(format!(
            "{} pixel bytes do not form a {width}x{height} RGBA image",
            rgba.len()
        ));
    }
    let mut raw = Vec::with_capacity((width as usize * 3 + 1) * height as usize);
    for line in rgba.chunks_exact(row) {
        // Filter type zero: each scanline is stored as is.
        raw.push(0);
        for pixel in line.as_chunks::<4>().0 {
            raw.extend_from_slice(&pixel[..3]);
        }
    }
    let mut zlib = Vec::with_capacity(raw.len() + raw.len() / 65_535 * 5 + 11);
    zlib.extend_from_slice(&[0x78, 0x01]);
    let mut blocks = raw.chunks(65_535).peekable();
    while let Some(block) = blocks.next() {
        zlib.push(u8::from(blocks.peek().is_none()));
        let length = u16::try_from(block.len()).expect("stored blocks hold at most 65 535 bytes");
        zlib.extend_from_slice(&length.to_le_bytes());
        zlib.extend_from_slice(&(!length).to_le_bytes());
        zlib.extend_from_slice(block);
    }
    zlib.extend_from_slice(&adler32(&raw).to_be_bytes());
    let mut header = Vec::with_capacity(13);
    header.extend_from_slice(&width.to_be_bytes());
    header.extend_from_slice(&height.to_be_bytes());
    // Eight bits per channel, RGB, deflate, adaptive filtering, no interlace.
    header.extend_from_slice(&[8, 2, 0, 0, 0]);
    let mut png = b"\x89PNG\r\n\x1a\n".to_vec();
    chunk(&mut png, *b"IHDR", &header)?;
    chunk(&mut png, *b"IDAT", &zlib)?;
    chunk(&mut png, *b"IEND", &[])?;
    Ok(png)
}

fn chunk(png: &mut Vec<u8>, kind: [u8; 4], data: &[u8]) -> Result<(), String> {
    let length = u32::try_from(data.len()).map_err(|_| "PNG chunk exceeds 4 GiB")?;
    png.extend_from_slice(&length.to_be_bytes());
    let start = png.len();
    png.extend_from_slice(&kind);
    png.extend_from_slice(data);
    let crc = crc32(&png[start..]);
    png.extend_from_slice(&crc.to_be_bytes());
    Ok(())
}

pub(super) fn crc32(bytes: &[u8]) -> u32 {
    let mut crc = u32::MAX;
    for &byte in bytes {
        crc ^= u32::from(byte);
        for _ in 0..8 {
            crc = (crc >> 1) ^ (0xEDB8_8320 & (crc & 1).wrapping_neg());
        }
    }
    !crc
}

fn adler32(bytes: &[u8]) -> u32 {
    let (mut a, mut b) = (1_u32, 0_u32);
    for chunk in bytes.chunks(5_552) {
        for &byte in chunk {
            a += u32::from(byte);
            b += a;
        }
        a %= 65_521;
        b %= 65_521;
    }
    (b << 16) | a
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use thrum_controls::Controls;

    use super::every_value_applied;

    #[test]
    fn a_capture_refuses_a_parameter_file_with_a_refused_entry() {
        let mut controls = Controls::new();
        controls
            .slider("sun.elevation", "Sun elevation", -8.0..=60.0)
            .add()
            .expect("slider");
        let path = Path::new("scene.params.json");
        let applied = controls
            .apply_file(r#"{"sun.elevation": 30}"#)
            .expect("json");
        assert_eq!(every_value_applied(path, &applied), Ok(()));
        let refused = controls
            .apply_file(r#"{"sun.elevation": 75}"#)
            .expect("json");
        let error = every_value_applied(path, &refused).expect_err("out of range");
        assert!(
            error.contains("scene.params.json has 1 refused entry"),
            "{error}"
        );
    }
}
