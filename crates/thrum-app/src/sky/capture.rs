//! Offscreen review capture of a sky scene: the same host and contribution as the window,
//! rendered to a PNG without a surface, after the game's reload has reported. A scene whose
//! picture builds up over frames is drawn on a held clock until it has settled, so the still
//! shows what the window shows; any other scene is one exact frame. It makes no presentation or
//! timing claim.

use std::path::Path;
#[cfg(target_os = "macos")]
use std::{
    cell::Cell,
    path::PathBuf,
    time::{Duration, Instant},
};

#[cfg(target_os = "macos")]
use thrum_asset_gpu::AwaitDrawnError;
#[cfg(target_os = "macos")]
use thrum_render::{
    capabilities::{
        DeviceCapabilities, DeviceRecipe, HardwareFeature, HardwareLaunchError, HardwareRequest,
        OpenedDevice, Recipe,
    },
    present::SurfaceProfile,
    runtime::{CaptureLimits, FrameConfig, FrameHost, SurfaceOutput},
    synthetic::{JITTER_FRAMES, OUTPUT_FORMAT},
};

#[cfg(target_os = "macos")]
use super::{ContentStatus, SkyGame, SkyScene, StillWorld};
#[cfg(target_os = "macos")]
use crate::Config;

/// Environment variable overriding how many frames a capture settles before it reads the
/// picture. `0` captures one exact frame, with no temporal reconstruction or history.
#[cfg(target_os = "macos")]
pub(super) const SETTLE_VARIABLE: &str = "THRUM_CAPTURE_SETTLE";
/// Frames a scene with temporal features is held for: two and a half full jitter sequences. From
/// noon to dusk, 99.9% of the 16-pixel tiles of the starter with its wall in shade are then within
/// 7 display codes of the same view after 624 frames, and no tile is more than 9 away. Holding it
/// for twice as long gains almost nothing.
pub(super) const SETTLE_FRAMES: u32 = 80;
/// The most frames an override may ask for.
const SETTLE_LIMIT: u32 = 10_000;
/// Longest wait for one held frame to finish on the device.
#[cfg(target_os = "macos")]
const FRAME_WAIT: Duration = Duration::from_secs(10);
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
        Ok(Captured {
            extent: [width, height],
            settled,
            look,
        }) => {
            println!(
                "{}: wrote {} ({width}x{height}, {})\n{}: {look}",
                config.name,
                path.display(),
                settled_frames(settled),
                config.name,
            );
        }
        Err(error) => {
            eprintln!("{}: capture to {}: {error}", config.name, path.display());
            std::process::exit(1);
        }
    }
}

/// What a capture wrote.
#[cfg(target_os = "macos")]
struct Captured {
    extent: [u32; 2],
    settled: u32,
    look: super::ResolvedLook,
}

#[cfg(target_os = "macos")]
fn capture(
    config: &Config,
    game: impl FnOnce() -> Result<SkyGame, super::SkyBuildError>,
    path: &Path,
) -> Result<Captured, String> {
    let mut game = game().map_err(|error| error.to_string())?;
    let settle = settle_frames(&mut game)?;
    apply_params(config.name, &mut game)?;
    let (device, queue, capabilities) =
        pollster::block_on(headless_device_for(&game)).map_err(|error| error.to_string())?;
    let extent = config.window_size;
    let still = Still::new(&device, extent, settle);
    let mut host = pollster::block_on(game.build_host(&capabilities, &queue, still.frame_config()))
        .map_err(|error| error.to_string())?;
    still.wait_drawn(&mut game, &mut host)?;
    reload(config.name, &mut game, &mut host, &still)?;
    let pixels = still.picture(&game, &mut host)?;
    drop(device);
    write_png(path, extent, &pixels)?;
    Ok(Captured {
        extent,
        settled: settle,
        look: host.resolved_look(),
    })
}

/// How many frames to settle `game` for: the override, or [`SETTLE_FRAMES`] when its picture
/// builds up over frames. Zero selects the exact single frame, which has no reconstruction.
#[cfg(target_os = "macos")]
pub(super) fn settle_frames(game: &mut SkyGame) -> Result<u32, String> {
    let requested = std::env::var(SETTLE_VARIABLE).ok();
    let frames = settle_choice(requested.as_deref(), game.builds_up_over_frames())?;
    if frames == 0 {
        game.look.sampling = super::Sampling::Spatial;
    }
    Ok(frames)
}

/// The frames `requested` names, or the default for a scene that does or does not build up.
fn settle_choice(requested: Option<&str>, temporal: bool) -> Result<u32, String> {
    match requested {
        None if temporal => Ok(SETTLE_FRAMES),
        None => Ok(0),
        Some(text) => text
            .parse()
            .ok()
            .filter(|frames| *frames <= SETTLE_LIMIT)
            .ok_or_else(|| {
                format!(
                    "THRUM_CAPTURE_SETTLE is {text:?}; name a number of frames from 0, one exact \
                     frame, to {SETTLE_LIMIT}"
                )
            }),
    }
}

/// What a capture reports about settling.
pub(super) fn settled_frames(frames: u32) -> String {
    match frames {
        0 => "one exact frame".to_owned(),
        1 => "settled for 1 frame".to_owned(),
        frames => format!("settled for {frames} frames"),
    }
}

/// The host of a sky scene drawn without a window.
#[cfg(target_os = "macos")]
pub(super) type Host = FrameHost<StillWorld, SkyScene>;

/// Draws a scene for one picture: exact committed endpoints, or ordinary frames on a held clock
/// that advance the scene's temporal history as the window's frames do.
#[cfg(target_os = "macos")]
pub(super) struct Still {
    extent: [u32; 2],
    settle: u32,
    /// Frames submitted so far, which is where the sub-pixel sample positions have got to.
    submitted: Cell<u32>,
    /// Where held frames are presented, in place of the window's drawable.
    output: Option<wgpu::TextureView>,
}

#[cfg(target_os = "macos")]
impl Still {
    /// Prepare to draw at `extent`, settling for `settle` frames before each picture.
    pub(super) fn new(device: &wgpu::Device, extent: [u32; 2], settle: u32) -> Self {
        let output = (settle > 0).then(|| {
            let [width, height] = extent;
            device
                .create_texture(&wgpu::TextureDescriptor {
                    label: Some("sky capture output"),
                    size: wgpu::Extent3d {
                        width,
                        height,
                        depth_or_array_layers: 1,
                    },
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: wgpu::TextureDimension::D2,
                    format: OUTPUT_FORMAT,
                    usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
                    view_formats: &[],
                })
                .create_view(&wgpu::TextureViewDescriptor::default())
        });
        Self {
            extent,
            settle,
            submitted: Cell::new(0),
            output,
        }
    }

    /// The configuration of the host this draws.
    pub(super) fn frame_config(&self) -> FrameConfig {
        FrameConfig {
            render_extent: self.extent,
            surface: self.output.as_ref().map(|_| SurfaceProfile {
                format: OUTPUT_FORMAT,
                extent: self.extent,
            }),
        }
    }

    /// Held frames drawn before each picture; zero for exact endpoints.
    pub(super) fn settle(&self) -> u32 {
        self.settle
    }

    /// Draw one frame and wait for the device to finish it, reading nothing back: a frame
    /// boundary at which uploads, a prepared material or a reload install.
    pub(super) fn draw(&self, host: &mut Host) -> Result<(), String> {
        self.draw_frame(host).map_err(|error| error.to_string())
    }

    fn draw_frame(&self, host: &mut Host) -> Result<(), AwaitDrawnError> {
        let Some(view) = &self.output else {
            return thrum_asset_gpu::draw_endpoint(host);
        };
        let deadline = Instant::now() + FRAME_WAIT;
        loop {
            let submitted = host
                .drive(
                    Duration::ZERO,
                    Some(&SurfaceOutput {
                        view,
                        extent: self.extent,
                    }),
                )
                .map_err(AwaitDrawnError::Frame)?
                .submitted;
            host.device_capabilities()
                .site()
                .poll(wgpu::PollType::Wait {
                    submission_index: None,
                    timeout: Some(FRAME_WAIT),
                })
                .map_err(|error| AwaitDrawnError::Device(format!("{error:?}")))?;
            if submitted {
                self.submitted.set(self.submitted.get().wrapping_add(1));
                return Ok(());
            }
            if Instant::now() >= deadline {
                return Err(AwaitDrawnError::Device(
                    "a held frame was not submitted".to_owned(),
                ));
            }
        }
    }

    /// Draw frames until the game's content is drawn, through the one content wait
    /// ([`thrum_asset_gpu::await_content`]): its deadline and failure policy, with the
    /// kit's composed [`ContentStatus`] as the probe. A game without content returns at once.
    pub(super) fn wait_drawn(&self, game: &mut SkyGame, host: &mut Host) -> Result<(), String> {
        thrum_asset_gpu::await_content(
            thrum_asset_gpu::Drawn::Any,
            || self.draw_frame(host),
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
            AwaitDrawnError::Deadline { .. } => {
                format!("{error}; check the asset store and the cooker's output")
            }
            error => error.to_string(),
        })
    }

    /// The settled picture, or the exact committed endpoint.
    pub(super) fn picture(&self, game: &SkyGame, host: &mut Host) -> Result<Vec<u8>, String> {
        let drain = |host: &mut Host| {
            game.drain_completed(host)
                .map_err(|error| error.to_string())
        };
        if self.settle == 0 {
            let pixels = host.capture_pixels().map_err(|error| error.to_string())?;
            drain(host)?;
            return Ok(pixels);
        }
        // Start every picture at the first sample position with no history, so it does not
        // depend on what was drawn, or for how many frames, while the content loaded.
        while !self.submitted.get().is_multiple_of(JITTER_FRAMES) {
            self.draw(host)?;
            drain(host)?;
        }
        host.invalidate_history();
        for _ in 1..self.settle {
            self.draw(host)?;
            drain(host)?;
        }
        let [width, height] = self.extent.map(u64::from);
        host.enable_submitted_capture_with_limits(
            1,
            CaptureLimits {
                staging_slots: 1,
                cpu_buffers: 1,
                // One padded staging copy and one packed image, four bytes a pixel each.
                byte_allowance: 8 * (width + 64) * height,
            },
        )
        .map_err(|error| error.to_string())?;
        self.draw(host)?;
        let deadline = Instant::now() + FRAME_WAIT;
        let image = loop {
            drain(host)?;
            if let Some(image) = host
                .try_submitted_image()
                .map_err(|error| error.to_string())?
            {
                break image;
            }
            if Instant::now() >= deadline {
                return Err("the settled frame's picture did not arrive".to_owned());
            }
            std::thread::yield_now();
        };
        host.disable_submitted_capture();
        Ok(image.rgba)
    }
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
fn reload(name: &str, game: &mut SkyGame, host: &mut Host, still: &Still) -> Result<(), String> {
    let deadline = Instant::now() + RELOAD_WAIT;
    let Some((reload, report)) = game.reload.as_mut() else {
        return Ok(());
    };
    reload().map_err(|error| error.to_string())?;
    loop {
        // Each drawn frame is a boundary at which a prepared reload can draw.
        still.draw(host)?;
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

    use super::{SETTLE_FRAMES, every_value_applied, settle_choice, settled_frames};

    #[test]
    fn a_capture_settles_only_a_scene_that_builds_up_unless_told_otherwise() {
        assert_eq!(settle_choice(None, true), Ok(SETTLE_FRAMES));
        assert_eq!(settle_choice(None, false), Ok(0));
        assert_eq!(settle_choice(Some("0"), true), Ok(0));
        assert_eq!(settle_choice(Some("12"), false), Ok(12));
        for refused in ["", "-1", "many", "10001"] {
            let error = settle_choice(Some(refused), true).expect_err(refused);
            assert!(error.contains("from 0"), "{error}");
        }
        assert_eq!(settled_frames(0), "one exact frame");
        assert_eq!(settled_frames(12), "settled for 12 frames");
    }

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
