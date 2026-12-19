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
    timing::PassExecution,
};

use crate::dev::costs::{self, Bound, Call, Completed, Gpu, Pass, PassState, Sheet, Sprites};

type Host = FrameHost<super::World, super::Source>;

/// Completed samples kept while the recorder waits for their submissions.
const SAMPLES: usize = 16;

/// The resolve pass reads timestamps back and is never itself timed.
const RESOLVE: &str = "timestamp query resolve/readback";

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

    pub(super) fn disarm(&mut self) {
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
            let completed = completed(sample, &declared);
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

/// The graph's declared passes with their timing categories, as the capture variant runs it.
pub(super) fn declared(host: &Host) -> Vec<(String, String)> {
    host.scene_graph_variant(true).map_or_else(
        |_| Vec::new(),
        |graph| {
            graph
                .pass_timings()
                .map(|(name, category)| (name.to_owned(), format!("{category:?}")))
                .collect()
        },
    )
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
    view: Option<thrum_render::sprite::SpriteView>,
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
        view: view.map(|view| (view.centre, view.pixels_per_unit)),
    }
}

fn nanos(duration: std::time::Duration) -> u64 {
    u64::try_from(duration.as_nanos()).unwrap_or(u64::MAX)
}

/// A completed sample's numbers, unrounded, with every declared pass classified.
fn completed(sample: &FrameSample, declared: &[(String, String)]) -> Completed {
    let gpu = if !sample.timing_requested {
        Gpu::NotRequested
    } else if sample.timing_fault {
        Gpu::TimingFault
    } else if let Some(timing) = &sample.gpu_pass_ns {
        let endpoints = timing.pass_endpoints();
        let mut passes: Vec<Pass> = timing
            .passes()
            .iter()
            .enumerate()
            .map(|(index, pass)| Pass {
                name: pass.name.to_string(),
                category: format!("{:?}", pass.category),
                state: PassState::Timed(pass.nanoseconds),
                at: endpoints.get(index).map(|at| [at.begin, at.end]),
            })
            .collect();
        for (name, category) in declared
            .iter()
            .map(|(n, c)| (n.as_str(), c.as_str()))
            .chain(std::iter::once((RESOLVE, "Readback")))
        {
            if passes.iter().any(|pass| pass.name == name) {
                continue;
            }
            let state = match timing.execution(name) {
                Some(PassExecution::Timed(ns)) => PassState::Timed(ns),
                Some(PassExecution::Unmeasured) => PassState::Unmeasured,
                Some(PassExecution::Cleared) => PassState::Cleared,
                Some(PassExecution::NotRun) | None => PassState::NotRun,
            };
            passes.push(Pass {
                name: name.to_owned(),
                category: category.to_owned(),
                state,
                at: None,
            });
        }
        Gpu::Timed {
            passes,
            span: timing.timed_pass_span_nanoseconds(),
            submission: timing.frame().map(|frame| frame.submission_order),
        }
    } else {
        Gpu::NoTimestampQueries
    };
    Completed {
        tick: sample.tick,
        submission: sample.submission_order,
        fraction: sample.presentation_alpha,
        extent: sample.render_extent,
        host_counted_ticks: sample.completed_ticks,
        tick_ns: nanos(sample.tick_cpu),
        extract_ns: nanos(sample.extract_cpu),
        upload_ns: nanos(sample.upload_cpu),
        encode_ns: nanos(sample.encode_cpu),
        wall_ns: nanos(sample.wall),
        render_ns: nanos(sample.render_cpu),
        gpu: Some(gpu),
        sprites: sample.sprites.map(|stats| Sprites {
            world_rows: stats.world_rows,
            frame_rows: stats.frame_rows,
            draws: stats.draws,
            shaded_pixels: stats.shaded_pixels,
            pending_sheet_rows: stats.pending_sheet_rows,
            missing_frame_rows: stats.missing_frame_rows,
            world_upload_rows: stats.world_upload_rows,
            world_upload_bytes: stats.world_upload_bytes as u64,
            order_upload_bytes: stats.order_upload_bytes as u64,
        }),
        interface_dropped_rows: sample.interface.map(|stats| stats.dropped_rows),
        uploaded_rows: sample.uploaded_rows,
        uploaded_bytes: sample.uploaded_bytes as u64,
        sheet_generation: sample.sprites.and_then(|stats| stats.sheet_generation),
    }
}
