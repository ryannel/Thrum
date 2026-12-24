//! Prepared draw bodies. Attachment and viewport selection stays with the
//! frame graph. The bound buffers and textures receive their usual live writes.

use crate::runtime::Instant;
#[cfg(target_os = "macos")]
use std::cell::Cell;
#[cfg(all(target_os = "macos", any(test, feature = "creation-counters")))]
use std::sync::OnceLock;

#[cfg(target_os = "macos")]
const DIAGNOSTIC_BUILD: bool = cfg!(any(test, feature = "creation-counters"));

/// Explicit arm of a Mac command-recording diagnostic.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[cfg(target_os = "macos")]
pub enum RecordingDiagnostic {
    /// Record the fullscreen draw bodies directly, with serial encoder finish.
    Direct,
    /// Use prepared draw bodies and finish the encoders serially.
    Serial,
    /// Use prepared draw bodies and finish the preceding encoder on a helper.
    Parallel,
}

#[cfg(all(target_os = "macos", any(test, feature = "creation-counters")))]
static DIAGNOSTIC: OnceLock<Option<RecordingDiagnostic>> = OnceLock::new();

/// Set the process-wide diagnostic arm before preparing any renderer.
/// Returns the rejected arm if the process already selected a different mode.
///
/// # Errors
/// The first renderer use fixes the mode if the process did not select an arm.
#[cfg(all(target_os = "macos", any(test, feature = "creation-counters")))]
pub fn set_recording_diagnostic(arm: RecordingDiagnostic) -> Result<(), RecordingDiagnostic> {
    if *DIAGNOSTIC.get_or_init(|| Some(arm)) == Some(arm) {
        Ok(())
    } else {
        Err(arm)
    }
}

/// Optional encoding measurements from a submitted frame.
#[derive(Clone, Debug, Default)]
pub struct CommandRecording {
    /// Frame reservation and encoder setup.
    pub prepare: RecordingSpan,
    /// Full scene recording, including the native boundary and any join.
    pub scene: RecordingSpan,
    /// Late output recording and timing readback preparation.
    pub output: RecordingSpan,
    /// Final encoder finish.
    pub finish: RecordingSpan,
    /// Ordered queue submission and its driver work.
    pub submit: RecordingSpan,
    /// Native boundary, when the native provider executed.
    pub native: Option<NativeRecording>,
    /// Re-recorded fullscreen pipeline, binding and draw commands.
    pub direct_commands: u32,
    /// Executions of prepared fullscreen draws.
    pub prepared_draws: u32,
    /// Buffers handed to the single queue submission.
    pub command_buffers: usize,
}

/// Recording costs at the native boundary. Every span uses the CPU clock of
/// the thread doing that stage, including the helper when selected.
#[derive(Clone, Debug, Default)]
pub struct NativeRecording {
    /// Finish of the wgpu encoder preceding MetalFX or the native witness.
    pub preceding_finish: RecordingSpan,
    /// Recording into the separate Metal encoder.
    pub record: RecordingSpan,
    /// Finish of the separate Metal encoder.
    pub finish: RecordingSpan,
    /// Wait to join a helper, or zero for serial recording.
    pub join: RecordingSpan,
    /// The preceding encoder finish ran on a helper.
    pub helper: bool,
}

/// Elapsed wall time and scheduled CPU time on the calling thread.
#[derive(Clone, Copy, Debug, Default)]
pub struct RecordingSpan {
    /// Wall time, including waits and preemption.
    pub wall_ns: u64,
    /// Time scheduled on this thread, when available.
    pub thread_ns: Option<u64>,
}

pub(crate) struct Clock {
    wall: Instant,
    cpu: Option<u64>,
}

impl Clock {
    pub(crate) fn start(enabled: bool) -> Option<Self> {
        enabled.then(|| Self {
            wall: Instant::now(),
            cpu: thread_time(),
        })
    }

    pub(crate) fn stop(start: Option<Self>) -> RecordingSpan {
        start.map_or_else(RecordingSpan::default, |start| RecordingSpan {
            wall_ns: u64::try_from(start.wall.elapsed().as_nanos()).unwrap_or(u64::MAX),
            thread_ns: start
                .cpu
                .zip(thread_time())
                .map(|(a, b)| b.saturating_sub(a)),
        })
    }
}

#[cfg(target_os = "macos")]
#[expect(
    unsafe_code,
    reason = "Darwin's read-only per-thread clock for diagnostic receipts"
)]
fn thread_time() -> Option<u64> {
    unsafe extern "C" {
        fn clock_gettime_nsec_np(clock_id: std::ffi::c_int) -> u64;
    }
    // Darwin's <time.h> defines CLOCK_THREAD_CPUTIME_ID as 16.
    const CLOCK_THREAD_CPUTIME_ID: std::ffi::c_int = 16;
    // SAFETY: a Darwin clock selector, with no pointers or mutable parameters.
    let cpu = unsafe { clock_gettime_nsec_np(CLOCK_THREAD_CPUTIME_ID) };
    (cpu != 0).then_some(cpu)
}

#[cfg(not(target_os = "macos"))]
fn thread_time() -> Option<u64> {
    None
}

#[cfg(target_os = "macos")]
fn mode() -> Option<RecordingDiagnostic> {
    #[cfg(any(test, feature = "creation-counters"))]
    {
        *DIAGNOSTIC.get_or_init(|| None)
    }
    #[cfg(not(any(test, feature = "creation-counters")))]
    {
        None
    }
}

pub(crate) fn observed() -> bool {
    #[cfg(target_os = "macos")]
    {
        mode().is_some()
    }
    #[cfg(not(target_os = "macos"))]
    {
        false
    }
}

#[cfg(target_os = "macos")]
pub(crate) fn parallel() -> bool {
    // The paired experiment removed worker CPU but added wall time through
    // the join. Keep it available to the observer and lifecycle tests.
    matches!(mode(), Some(RecordingDiagnostic::Parallel))
}

pub(crate) fn prepares_draws(recipe: crate::capabilities::Recipe) -> bool {
    recipe == crate::capabilities::Recipe::AppleTile && draw_bundles_enabled()
}

#[cfg(target_os = "macos")]
fn draw_bundles_enabled() -> bool {
    !matches!(mode(), Some(RecordingDiagnostic::Direct))
}

#[cfg(not(target_os = "macos"))]
fn draw_bundles_enabled() -> bool {
    false
}

pub(crate) fn fullscreen_bundle(
    device: &wgpu::Device,
    label: &'static str,
    formats: &[Option<wgpu::TextureFormat>],
    depth: Option<wgpu::TextureFormat>,
    pipeline: &crate::runtime::RenderPipeline,
    groups: &[&wgpu::BindGroup],
) -> wgpu::RenderBundle {
    let mut encoder = device.create_render_bundle_encoder(&wgpu::RenderBundleEncoderDescriptor {
        label: Some(label),
        color_formats: formats,
        depth_stencil: depth.map(|format| wgpu::RenderBundleDepthStencil {
            format,
            depth_read_only: false,
            stencil_read_only: true,
        }),
        sample_count: 1,
        multiview: None,
    });
    #[cfg(live_shaders)]
    pipeline.recorded_in_a_bundle();
    encoder.set_pipeline(pipeline);
    for (index, group) in (0..).zip(groups) {
        encoder.set_bind_group(index, *group, &[]);
    }
    encoder.draw(0..3, 0..1);
    encoder.finish(&wgpu::RenderBundleDescriptor { label: Some(label) })
}

#[cfg(target_os = "macos")]
thread_local! {
    static DRAW_COUNTS: Cell<Option<(u32, u32)>> = const { Cell::new(None) };
}

pub(crate) fn count_draws(run: bool) {
    #[cfg(target_os = "macos")]
    if DIAGNOSTIC_BUILD && run {
        DRAW_COUNTS.set(Some((0, 0)));
    }
    #[cfg(not(target_os = "macos"))]
    let _ = run;
}

pub(crate) fn take_draw_counts() -> (u32, u32) {
    #[cfg(target_os = "macos")]
    {
        if DIAGNOSTIC_BUILD {
            DRAW_COUNTS.take().unwrap_or_default()
        } else {
            (0, 0)
        }
    }
    #[cfg(not(target_os = "macos"))]
    {
        (0, 0)
    }
}

pub(crate) fn draw_fullscreen(
    pass: &mut wgpu::RenderPass<'_>,
    pipeline: &crate::runtime::RenderPipeline,
    groups: &[&wgpu::BindGroup],
    bundle: Option<&wgpu::RenderBundle>,
) {
    #[cfg(target_os = "macos")]
    if DIAGNOSTIC_BUILD {
        DRAW_COUNTS.update(|counts| {
            counts.map(|(direct, prepared)| {
                if bundle.is_some() {
                    (direct, prepared + 1)
                } else {
                    (
                        direct + 2 + u32::try_from(groups.len()).expect("fullscreen bindings"),
                        prepared,
                    )
                }
            })
        });
    }
    if let Some(bundle) = bundle {
        pass.execute_bundles([bundle]);
    } else {
        pass.set_pipeline(pipeline);
        for (index, group) in (0..).zip(groups) {
            pass.set_bind_group(index, *group, &[]);
        }
        pass.draw(0..3, 0..1);
    }
}
