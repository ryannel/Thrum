//! The host's half of frame costs: what one pictured submission cost, joined by submission.
//!
//! The world's advance leaves the rule times of the ticks it committed here. When the host
//! submits the frame a picture's capture is armed for, readback binds that call, the graph's
//! declared passes and the sheets the frame drew to the picture's session and submission.
//! Completed frame samples arrive later, in any order, and join their own submission only.

use std::collections::VecDeque;

use thrum_asset_gpu::ProductLease;
use thrum_render::{
    runtime::{FrameHost, FrameSample},
    sprite::SpriteSheetSource,
};

use crate::dev::costs::{self, Bound, Call, Scene, Sheet};

type Host = FrameHost<super::World, super::Source>;

/// Completed samples kept while the recorder waits for their submissions.
const SAMPLES: usize = 16;

#[derive(Default)]
pub(super) struct Mail {
    /// An agent asked for frame costs.
    pub(super) armed: bool,
    /// Armed frames ask for GPU timestamps.
    pub(super) gpu: bool,
    /// The rules of the last advance's committed ticks.
    pub(super) call: Option<Call>,
    /// Completed samples, newest last, while armed.
    samples: VecDeque<FrameSample>,
    /// The cooked sheets the scene binds.
    pub(super) lease: Option<ProductLease>,
    /// The picture whose capture the shell armed for its latest drive.
    pub(super) armed_picture: Option<u64>,
    /// The picture whose submission is bound.
    bound_session: Option<u64>,
    /// The latest submission readback saw.
    seen_submission: Option<u64>,
}

impl Mail {
    pub(super) fn observe(&mut self, sample: &FrameSample) {
        if !self.armed {
            return;
        }
        if self.samples.len() == SAMPLES {
            self.samples.pop_front();
        }
        let mut sample = sample.clone();
        sample.detach_gpu_timing();
        self.samples.push_back(sample);
    }

    /// Follow what the tools ask for, and give them the samples that have come.
    pub(super) fn hear(&mut self, recorder: &mut costs::Recorder) {
        let (armed, gpu) = (recorder.armed(), recorder.wants_gpu());
        if self.armed && !armed {
            self.disarm();
        }
        (self.armed, self.gpu) = (armed, gpu);
        self.join(recorder);
    }

    fn disarm(&mut self) {
        self.samples.clear();
        self.call = None;
        self.bound_session = None;
    }

    /// Join every kept sample to the bound submission it belongs to.
    pub(super) fn join(&mut self, recorder: &mut costs::Recorder) {
        self.samples.retain(|sample| {
            let Some(declared) = recorder.declared(sample.submission_order) else {
                return true;
            };
            let completed = thrum_app::frame_costs::completed(sample, &declared);
            recorder.complete(completed);
            false
        });
    }

    /// The submission a newly armed picture captured, the first after the shell armed it.
    pub(super) fn captured(&mut self, latest: Option<u64>) -> Option<(u64, u64)> {
        let seen = std::mem::replace(&mut self.seen_submission, latest);
        let session = self.armed_picture?;
        let submission = latest.filter(|latest| Some(*latest) != seen)?;
        if !self.armed || self.bound_session == Some(session) {
            return None;
        }
        self.bound_session = Some(session);
        Some((session, submission))
    }

    pub(super) fn sheets(&self) -> (Vec<Sheet>, Option<u64>) {
        let Some(publication) = self
            .lease
            .as_ref()
            .and_then(SpriteSheetSource::sheet_publication)
        else {
            return (Vec::new(), None);
        };
        let sheets = publication
            .sheets
            .iter()
            .map(|page| {
                let texture = page.product.texture();
                let format = texture.format();
                let bytes = texture
                    .levels()
                    .iter()
                    .map(|level| {
                        u64::from(level.bytes_per_row(format))
                            * u64::from(level.rows_per_image(format))
                            * u64::from(level.depth)
                    })
                    .sum::<u64>()
                    * u64::from(texture.array_layers().max(1));
                let top = texture.levels().first();
                Sheet {
                    name: page.name.clone(),
                    pages: texture.array_layers().max(1),
                    extent: top.map_or([0, 0], |level| [level.width, level.height]),
                    format: format!("{format:?}"),
                    bytes,
                }
            })
            .collect();
        (sheets, Some(publication.generation))
    }
}

/// The sprite rows' storage, as the host reports it.
pub(super) fn row_storage(host: &Host) -> Option<u64> {
    host.storage_report()
        .lines()
        .find_map(|line| line.strip_prefix("sprite rows bytes=")?.trim().parse().ok())
}

/// Bind a pictured submission with what the host knew when it submitted it.
pub(super) fn bound(
    session: u64,
    submission: u64,
    digest: u64,
    call: Option<Call>,
    declared: Vec<(String, String)>,
    (sheets, publication): (Vec<Sheet>, Option<u64>),
    row_storage_bytes: Option<u64>,
    view: Option<costs::Seen>,
    scene: Option<Scene>,
) -> Bound {
    Bound {
        session,
        submission,
        digest: format!("{digest:016x}"),
        call: call.unwrap_or_default(),
        declared,
        sheets,
        publication,
        row_storage_bytes,
        view,
        scene,
    }
}
