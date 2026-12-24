//! Output policy and the AppKit full-screen hold, independent of the render owner.

use std::time::Duration;
use thrum_render::{
    governor::{Limit, QualityState},
    runtime::{ExtentRequest, SceneKind},
    synthetic::RenderScale,
};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) struct OutputScale {
    pub(super) step: RenderScale,
    pub(super) forced: bool,
}

pub(super) fn resolve(
    kind: SceneKind,
    fullscreen: bool,
    panel_hz: f32,
    registry: RenderScale,
    forced: Option<RenderScale>,
) -> OutputScale {
    let (step, forced) = match (kind, forced) {
        (SceneKind::ThreeD, Some(step)) => (step, true),
        (SceneKind::ThreeD, None) if fullscreen && panel_hz > 60.0 => (registry, false),
        (SceneKind::TwoD, _) | (SceneKind::ThreeD, None) => (RenderScale::Native, false),
    };
    OutputScale { step, forced }
}

/// How much of the panel a full screen's picture is rebuilt for before the layer stretches it.
///
/// The scaler and everything after it work at that size, whatever the picture is drawn at. So when
/// the governor has drawn it as small as it may and the graphics chip is still too slow, the output
/// comes down to the drawn size, which costs sharpness and no drawn pixel. It stays there until the
/// full screen or its display is left: new targets take a moment to build, and going back would
/// bring back the load that they were built for.
#[derive(Default)]
pub(super) struct FittedOutput {
    wanting: u32,
    given: bool,
}

impl FittedOutput {
    /// Pictures in a row that want for time. A burst is over before new targets are built.
    const WANTING: u32 = 30;
    const LEAST: RenderScale = RenderScale::Percent67;

    /// Note the quality of one governed picture in a full screen that shows the whole panel. True
    /// when the output has just come down.
    pub(super) fn note(&mut self, state: &QualityState) -> bool {
        if self.given {
            return false;
        }
        let least = state.scale.percent() <= Self::LEAST.percent();
        self.wanting = if least && state.limit == Limit::Graphics {
            self.wanting + 1
        } else {
            0
        };
        self.given = self.wanting >= Self::WANTING;
        self.given
    }

    pub(super) fn reset(&mut self) {
        *self = Self::default();
    }

    pub(super) fn step(&self, registry: RenderScale) -> RenderScale {
        if self.given { Self::LEAST } else { registry }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) struct OutputRequest {
    pub(super) backing: [u32; 2],
    pub(super) scale: OutputScale,
}

impl OutputRequest {
    pub(super) fn extent(self) -> [u32; 2] {
        ExtentRequest::scaled_extent(self.backing, self.scale.step)
    }

    pub(super) fn generation(
        self,
        backing_scale: u64,
        format: wgpu::TextureFormat,
        device: u64,
    ) -> ExtentRequest {
        ExtentRequest {
            extent: self.backing,
            output_scale: self.scale.step,
            output_scale_forced: self.scale.forced,
            backing_scale,
            format,
            device,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum ModeEvent {
    Start(bool),
    Complete(bool),
}

#[derive(Default)]
pub(super) struct ModeChange {
    fullscreen: bool,
    held_until: Option<Duration>,
    published: Option<OutputRequest>,
    publish_completion: bool,
}

impl ModeChange {
    const LIMIT: Duration = Duration::from_secs(3);

    pub(super) fn fullscreen(&self) -> bool {
        self.fullscreen
    }

    pub(super) fn held(&self) -> bool {
        self.held_until.is_some()
    }

    pub(super) fn expire(
        &mut self,
        now: Duration,
        reported_mode: impl FnOnce() -> bool,
    ) -> Option<bool> {
        if self.held_until.is_some_and(|at| now >= at) {
            let fullscreen = reported_mode();
            self.event(ModeEvent::Complete(fullscreen), now);
            Some(fullscreen)
        } else {
            None
        }
    }

    pub(super) fn deadline(&self) -> Option<Duration> {
        self.held_until
    }

    pub(super) fn event(&mut self, event: ModeEvent, now: Duration) {
        match event {
            ModeEvent::Start(_) => self.held_until = Some(now + Self::LIMIT),
            ModeEvent::Complete(fullscreen) => {
                self.publish_completion |= self.held_until.take().is_some();
                self.fullscreen = fullscreen;
            }
        }
    }

    /// During a hold this is also the pair a display-format or device change uses.
    pub(super) fn current(&self) -> Option<OutputRequest> {
        self.published
    }

    pub(super) fn observe(
        &mut self,
        backing: [u32; 2],
        scale: impl FnOnce(bool) -> OutputScale,
    ) -> Option<OutputRequest> {
        if self.held() {
            return None;
        }
        let next = OutputRequest {
            backing,
            scale: scale(self.fullscreen),
        };
        if !std::mem::take(&mut self.publish_completion) && self.published == Some(next) {
            return None;
        }
        self.published = Some(next);
        Some(next)
    }
}

#[cfg(test)]
mod tests;
