//! A one-shot observer of the T2 submitted-output tap.
use thrum_render::{
    runtime::{CaptureLimits, FrameError, FrameHost, FrameWorld, SceneSource, SubmittedImage},
    synthetic::CaptureSource,
};

pub(crate) type Reply = (u64, Result<SubmittedImage, FrameError>);

#[derive(Default)]
pub(crate) struct NextPicture {
    seen: Option<u64>,
    active: Option<u64>,
}

impl NextPicture {
    pub(crate) fn arm<W: FrameWorld, V: SceneSource<W::Page>>(
        &mut self,
        host: &mut FrameHost<W, V>,
        request: Option<u64>,
    ) -> Option<Reply> {
        let id = request?;
        if self.seen == Some(id) {
            return None;
        }
        self.seen = Some(id);
        if self.active.take().is_some() {
            host.disable_submitted_capture();
        }
        let limits = CaptureLimits {
            staging_slots: 1,
            cpu_buffers: 1,
            ..CaptureLimits::default()
        };
        match host.enable_submitted_capture_from(id, limits, CaptureSource::Sdr) {
            Ok(()) => {
                self.active = Some(id);
                None
            }
            Err(error) => Some((id, Err(error))),
        }
    }

    pub(crate) fn collect<W: FrameWorld, V: SceneSource<W::Page>>(
        &mut self,
        host: &mut FrameHost<W, V>,
    ) -> Option<Reply> {
        let id = self.active?;
        let image = match host.try_submitted_image() {
            Ok(Some(image)) => Ok(image),
            Ok(None) => return None,
            Err(error) => Err(error),
        };
        host.disable_submitted_capture();
        self.active = None;
        Some((id, image))
    }
}
