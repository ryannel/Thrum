//! What one submitted frame of a 2D game cost, joined by its capture session and submission.
//!
//! The recorder keeps a short ring of pictured submissions while an agent has asked for frame
//! costs. Each entry is bound when the host submits the pictured frame (the rule times of the
//! ticks that call committed, the sheets the frame bound and the declared passes), and completed
//! when that submission's frame sample arrives, in whatever order samples complete. A report is
//! built only when asked for, from those two halves of one submission and nothing else.
//!
//! Host time and GPU time are different clocks: the report never adds one into the other.

use std::collections::VecDeque;

use serde_json::{Value, json};

use crate::{Error, Result};

/// Version of the report's JSON shape.
pub const SCHEMA: &str = "thrum.frame_costs/1";

/// Pictured submissions retained for a later read.
pub const RETAINED: usize = 8;

const NO_CULLING: &str =
    "the 2D sprite pass draws every accepted row and has no culling stage to count";
const NO_3D: &str = "a 2D scene draws no 3D content";
const NOT_COUNTED: &str =
    "the report counts no 3D content; the time of each 3D pass is under `gpu`, by name";

/// One rule's time over the ticks one host call committed.
#[derive(Clone, Debug, PartialEq)]
pub struct RuleCost {
    /// The scene the rule was written in.
    pub scene: String,
    /// The phase it ran in, when it was written for one.
    pub phase: Option<Value>,
    /// The rule's path.
    pub rule: String,
    /// Nanoseconds inside the rule, summed over the call's ticks.
    pub nanos: u64,
    /// Ticks in which the rule ran.
    pub runs: u32,
}

/// The rules of the ticks one host call committed.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Call {
    /// Ticks committed in the call.
    pub ticks: u32,
    /// Rules in the order the scenes write them.
    pub rules: Vec<RuleCost>,
}

/// What happened to one pass of the submitted graph.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PassState {
    /// Ran and was timed, in nanoseconds; zero at timestamp precision is still timed.
    Timed(f64),
    /// Declared by the graph and not run in this frame.
    NotRun,
    /// Ran without a timestamp pair.
    Unmeasured,
    /// Ran as a clear with no rasterising work.
    Cleared,
}

/// One pass of the submitted graph.
#[derive(Clone, Debug, PartialEq)]
pub struct Pass {
    /// The pass's diagnostic name.
    pub name: String,
    /// Its declared timing category.
    pub category: String,
    /// Whether and how it ran.
    pub state: PassState,
    /// For a timed pass, its begin and end in nanoseconds from the start of the timed span, from
    /// the same two counters as its time. Either may lie outside the span.
    pub at: Option<[f64; 2]>,
}

/// GPU time for one submission, or why there is none.
#[derive(Clone, Debug, PartialEq)]
pub enum Gpu {
    /// The frame was submitted without asking for timestamps.
    NotRequested,
    /// The adapter offers no timestamp queries.
    NoTimestampQueries,
    /// Timestamps were requested and the readback failed.
    TimingFault,
    /// Timestamps were read back.
    Timed {
        /// Every pass of the graph, timed or not, in execution order.
        passes: Vec<Pass>,
        /// First timed pass begin to output end, including the work between passes.
        span: Option<f64>,
        /// The submission the timestamps name.
        submission: Option<u64>,
    },
}

/// Sprite pass counts for one submission.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Sprites {
    /// World rows accepted.
    pub world_rows: u32,
    /// Frame rows accepted.
    pub frame_rows: u32,
    /// Draws the sprite pass recorded.
    pub draws: u32,
    /// Projected quad area clipped to the output, overdraw included.
    pub shaded_pixels: f64,
    /// Rows waiting on a sheet that is not resident.
    pub pending_sheet_rows: u32,
    /// Rows naming a frame their sheet lacks.
    pub missing_frame_rows: u32,
    /// World rows written to the queue.
    pub world_upload_rows: u32,
    /// Bytes of world row writes.
    pub world_upload_bytes: u64,
    /// Bytes of order-list writes.
    pub order_upload_bytes: u64,
}

/// A completed frame sample's numbers, as the frame host recorded them.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Completed {
    /// Last complete world tick the draw used.
    pub tick: u64,
    /// GPU submission order.
    pub submission: u64,
    /// Fraction between the previous and current committed ticks.
    pub fraction: f32,
    /// Pixel extent of the drawn scene.
    pub extent: [u32; 2],
    /// Committed updates the frame host counted in this call.
    pub host_counted_ticks: u32,
    /// CPU time inside the world's advance callback, rules included.
    pub tick_ns: u64,
    /// CPU time for extraction.
    pub extract_ns: u64,
    /// CPU time for upload.
    pub upload_ns: u64,
    /// CPU time for encoding and submission.
    pub encode_ns: u64,
    /// CPU wall time of the whole drive call.
    pub wall_ns: u64,
    /// CPU wall time attributable to the render owner.
    pub render_ns: u64,
    /// Whether the frame asked for GPU timestamps.
    pub gpu: Option<Gpu>,
    /// Sprite pass counts, for a 2D scene.
    pub sprites: Option<Sprites>,
    /// Interface rows dropped for invalid input or capacity.
    pub interface_dropped_rows: Option<u32>,
    /// Records whose changed bytes were enqueued.
    pub uploaded_rows: u32,
    /// Queue payload bytes.
    pub uploaded_bytes: u64,
    /// Store generation of the sheets this frame drew with.
    pub sheet_generation: Option<u64>,
}

/// One resident sheet the frame bound.
#[derive(Clone, Debug, PartialEq)]
pub struct Sheet {
    /// Manifest name.
    pub name: String,
    /// Array pages.
    pub pages: u32,
    /// Texel extent of the largest level.
    pub extent: [u32; 2],
    /// Stored pixel format.
    pub format: String,
    /// Logical bytes of every level of every page.
    pub bytes: u64,
}

/// What the host knew when it submitted a pictured frame.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Bound {
    /// T2 capture session of the picture.
    pub session: u64,
    /// The submission T2 captured.
    pub submission: u64,
    /// World digest of the drawn tick.
    pub digest: String,
    /// The rules of the ticks this submission's call committed.
    pub call: Call,
    /// The graph's declared passes as `(name, category)`.
    pub declared: Vec<(String, String)>,
    /// Sheets of the publication the frame drew, as the scene binds them.
    pub sheets: Vec<Sheet>,
    /// Store generation of that publication.
    pub publication: Option<u64>,
    /// Bytes of the sprite rows' storage at its capacity.
    pub row_storage_bytes: Option<u64>,
    /// The camera the frame was drawn through.
    pub view: Option<Seen>,
}

/// The camera of a picture, so that a tool can tell two pictures that frame the same thing.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Seen {
    /// The world point at the centre of a 2D view, and output pixels per world unit.
    Flat([f64; 2], f32),
    /// A 3D view.
    Solid {
        /// Where the camera is, in metres.
        eye: [f32; 3],
        /// The way it looks.
        forward: [f32; 3],
        /// The way that is up in the picture.
        up: [f32; 3],
        /// Its vertical field of view, in degrees.
        fov: f32,
    },
}

impl Seen {
    /// The camera as a report spells it.
    #[must_use]
    pub fn told(self) -> Value {
        match self {
            Self::Flat(centre, pixels_per_unit) => {
                json!({"centre": centre, "pixels_per_unit": pixels_per_unit})
            }
            Self::Solid {
                eye,
                forward,
                up,
                fov,
            } => json!({"eye": eye, "forward": forward, "up": up, "fov": fov}),
        }
    }
}

/// The picture T2 returned for the bound submission.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pictured {
    /// Device generation the picture was drawn on.
    pub device_generation: u64,
    /// The committed tick the picture shows.
    pub tick: u64,
}

struct Entry {
    bound: Bound,
    pictured: Option<Pictured>,
    completed: Option<Completed>,
    mismatch: Option<String>,
}

/// Frame costs for the pictured submissions of one running game.
#[derive(Default)]
pub struct Recorder {
    armed: bool,
    gpu: bool,
    entries: VecDeque<Entry>,
    newest_session: Option<u64>,
    work: u64,
}

impl Recorder {
    /// Start keeping costs. With `gpu` false, frames are submitted without timestamps.
    pub fn arm(&mut self, gpu: bool) {
        self.armed = true;
        self.gpu = gpu;
    }

    /// Stop keeping costs and forget every retained report.
    pub fn disarm(&mut self) {
        self.armed = false;
        self.entries.clear();
    }

    /// Whether an agent asked for frame costs.
    #[must_use]
    pub fn armed(&self) -> bool {
        self.armed
    }

    /// Whether armed frames ask for GPU timestamps.
    #[must_use]
    pub fn wants_gpu(&self) -> bool {
        self.armed && self.gpu
    }

    /// Units of report work done: bindings, samples kept, pictures matched and reports built.
    #[must_use]
    pub fn work(&self) -> u64 {
        self.work
    }

    /// Reports retained.
    #[must_use]
    pub fn retained(&self) -> usize {
        self.entries.len()
    }

    /// Bind a pictured submission when the host submits it.
    pub fn bind(&mut self, bound: Bound) {
        if !self.armed {
            return;
        }
        self.work += 1;
        self.newest_session = self.newest_session.max(Some(bound.session));
        self.entries
            .retain(|entry| entry.bound.session != bound.session);
        if self.entries.len() == RETAINED {
            self.entries.pop_front();
        }
        self.entries.push_back(Entry {
            bound,
            pictured: None,
            completed: None,
            mismatch: None,
        });
    }

    /// The declared passes of a bound submission still waiting for its frame sample.
    #[must_use]
    pub fn declared(&self, submission: u64) -> Option<Vec<(String, String)>> {
        self.entries
            .iter()
            .find(|entry| entry.bound.submission == submission && entry.completed.is_none())
            .map(|entry| entry.bound.declared.clone())
    }

    /// Join a completed frame sample to its own submission, whenever it arrives.
    pub fn complete(&mut self, completed: Completed) {
        if let Some(entry) = self
            .entries
            .iter_mut()
            .find(|entry| entry.bound.submission == completed.submission)
        {
            self.work += 1;
            entry.completed = Some(completed);
        }
    }

    /// Record the picture T2 returned for `session`, refusing a report whose picture shows
    /// another submission.
    pub fn pictured(&mut self, session: u64, submission: u64, pictured: Pictured) {
        if let Some(entry) = self
            .entries
            .iter_mut()
            .find(|entry| entry.bound.session == session)
        {
            self.work += 1;
            if entry.bound.submission == submission {
                entry.pictured = Some(pictured);
            } else {
                entry.mismatch = Some(format!(
                    "the picture shows submission {submission}, the host bound submission {}",
                    entry.bound.submission
                ));
            }
        }
    }

    /// Build the report for one pictured submission.
    ///
    /// # Errors
    /// Refuses a session and submission this game never pictured with costs, one that has left
    /// the retained ring, and one whose picture and host binding disagree.
    pub fn report(&mut self, session: u64, submission: u64) -> Result<Value> {
        let Some(entry) = self
            .entries
            .iter()
            .find(|entry| entry.bound.session == session)
        else {
            let expired = self.newest_session.is_some_and(|newest| session <= newest);
            return Err(Error::invalid(
                "frame costs",
                if expired {
                    format!(
                        "session {session} has expired: the game keeps the last {RETAINED} pictured submissions"
                    )
                } else {
                    format!(
                        "session {session} is unknown: take a picture after starting frame costs"
                    )
                },
            ));
        };
        if entry.bound.submission != submission {
            return Err(Error::invalid(
                "frame costs",
                format!(
                    "session {session} pictured submission {}, not {submission}",
                    entry.bound.submission
                ),
            ));
        }
        if let Some(mismatch) = &entry.mismatch {
            return Err(Error::invalid("frame costs", mismatch.clone()));
        }
        self.work += 1;
        let started = super::Instant::now();
        let mut report = build(entry);
        report["observer"] = json!({
            "report_ns": u64::try_from(started.elapsed().as_nanos()).unwrap_or(u64::MAX),
            "work": self.work,
        });
        Ok(report)
    }
}

fn build(entry: &Entry) -> Value {
    let bound = &entry.bound;
    let mut report = json!({
        "schema": SCHEMA,
        "session": bound.session,
        "submission": bound.submission,
        "digest": bound.digest,
    });
    if let Some(pictured) = entry.pictured {
        report["device_generation"] = pictured.device_generation.into();
        report["picture_tick"] = pictured.tick.into();
    }
    if let Some(view) = bound.view {
        report["view"] = view.told();
    }
    let Some(completed) = &entry.completed else {
        report["state"] = "pending".into();
        report["reason"] = "the submission's frame sample has not completed yet".into();
        return report;
    };
    report["state"] = "ready".into();
    report["tick"] = completed.tick.into();
    report["fraction"] = completed.fraction.into();
    report["extent"] = json!(completed.extent);
    report["host"] = host(bound, completed);
    report["gpu"] = gpu(bound, completed);
    report["sprites"] = sprites(completed);
    report["memory"] = memory(bound, completed);
    let (culling, solid) = if completed.sprites.is_some() {
        (NO_CULLING, NO_3D)
    } else {
        (NOT_COUNTED, NOT_COUNTED)
    };
    report["inapplicable"] = json!({
        "culling": culling,
        "depth": solid,
        "shadows": solid,
        "lights": solid,
        "meshes": solid,
        "terrain": solid,
        "plants": solid,
        "water": solid,
        "sky": solid,
    });
    report
}

fn host(bound: &Bound, completed: &Completed) -> Value {
    let call = &bound.call;
    let tick = if call.ticks == 0 {
        json!({
            "ns": completed.tick_ns,
            "ticks": 0,
            "rules": Value::Null,
            "rules_reason": "this picture served no tick, so no rule ran for it",
        })
    } else {
        let ruled: u64 = call.rules.iter().map(|rule| rule.nanos).sum();
        let outside = i128::from(completed.tick_ns) - i128::from(ruled);
        json!({
            "ns": completed.tick_ns,
            "ticks": call.ticks,
            "rules": call.rules.iter().map(|rule| json!({
                "scene": rule.scene,
                "phase": rule.phase,
                "rule": rule.rule,
                "ns": rule.nanos,
                "runs": rule.runs,
            })).collect::<Vec<_>>(),
            "outside_rules": {
                "name": "outside rules: input, dev link and tick scheduling",
                "ns": i64::try_from(outside).unwrap_or(i64::MAX),
            },
        })
    };
    json!({
        "clock": "host CPU",
        "tick": tick,
        "host_counted_ticks": completed.host_counted_ticks,
        "extract_ns": completed.extract_ns,
        "upload_ns": completed.upload_ns,
        "encode_submit_ns": completed.encode_ns,
        "render_ns": completed.render_ns,
        "wall_ns": completed.wall_ns,
    })
}

fn gpu(bound: &Bound, completed: &Completed) -> Value {
    let reason = |state: &str, reason: &str| json!({"clock": "GPU timestamps", "state": state, "reason": reason});
    match &completed.gpu {
        None | Some(Gpu::NotRequested) => reason(
            "not_requested",
            "frame costs were started without GPU timing, so this frame asked for no timestamps",
        ),
        Some(Gpu::NoTimestampQueries) => reason(
            "no_timestamp_queries",
            "the adapter offers no timestamp queries",
        ),
        Some(Gpu::TimingFault) => reason(
            "timing_fault",
            "the frame asked for timestamps and their readback failed",
        ),
        Some(Gpu::Timed {
            passes,
            span,
            submission,
        }) => {
            if submission.is_some_and(|timed| timed != bound.submission) {
                return reason(
                    "timing_fault",
                    "the timestamps name another submission, so they are not this frame's",
                );
            }
            let timed: f64 = passes
                .iter()
                .filter_map(|pass| match pass.state {
                    PassState::Timed(ns) => Some(ns),
                    _ => None,
                })
                .sum();
            let split = span_split(passes, *span);
            let rows: Vec<_> = passes
                .iter()
                .enumerate()
                .map(|(index, pass)| {
                    let (state, ns) = match pass.state {
                        PassState::Timed(ns) => ("timed", Some(ns)),
                        PassState::NotRun => ("not_run", None),
                        PassState::Unmeasured => ("unmeasured", None),
                        PassState::Cleared => ("cleared", None),
                    };
                    let mut row = json!({"name": pass.name, "category": pass.category, "state": state, "ns": ns});
                    if let (PassState::Timed(_), Some([begin, end])) = (pass.state, pass.at) {
                        row["begin_ns"] = json!(begin);
                        row["end_ns"] = json!(end);
                    }
                    if let Ok(split) = &split
                        && let Some(part) = split.passes.iter().find(|part| part.index == index)
                    {
                        row["alone_ns"] = json!(part.alone);
                        row["outside_span_ns"] = json!(part.outside);
                    }
                    row
                })
                .collect();
            json!({
                "clock": "GPU timestamps",
                "state": "timed",
                "passes": rows,
                "timed_ns": timed,
                "timed_span_ns": span,
                "split": match &split {
                    Ok(split) => json!({
                        "state": "split",
                        "span_ns": split.span,
                        "alone_ns": split.passes.iter().map(|part| part.alone).sum::<f64>(),
                        "shared_ns": split.shared.iter().map(|(_, ns)| ns).sum::<f64>(),
                        "shared": split.shared.iter().map(|(names, ns)| json!({"passes": names, "ns": ns})).collect::<Vec<_>>(),
                        "uncovered_ns": split.uncovered,
                    }),
                    Err(reason) => json!({"state": "unavailable", "reason": reason}),
                },
            })
        }
    }
}

/// One timed pass's share of the span.
#[derive(Clone, Debug, PartialEq)]
pub struct PassSplit {
    /// The pass's index in the report's pass list.
    pub index: usize,
    /// Time inside the span when no other timed pass ran.
    pub alone: f64,
    /// Time the pass ran before the span began or after it ended; in none of the three parts.
    pub outside: f64,
}

/// The timed span cut into time one pass ran alone, time several ran together and time none ran.
#[derive(Clone, Debug, PartialEq)]
pub struct SpanSplit {
    /// The span's length in nanoseconds.
    pub span: f64,
    /// Each timed pass, in report order.
    pub passes: Vec<PassSplit>,
    /// Time two or more passes ran together, by the passes sharing it, in first-shared order.
    pub shared: Vec<(Vec<String>, f64)>,
    /// Time inside the span no timed pass ran.
    pub uncovered: f64,
}

/// Sweeps the timed passes' recorded endpoints over the span.
///
/// Each pass is the half-open interval between its counters, cut to `[0, span)`. Between
/// consecutive endpoints the set of running passes is constant, so each piece is uncovered, one
/// pass's alone time or time shared by the passes named; the three parts sum to the span. Shared
/// time is charged to no pass. A pass is never placed from its duration or a sum.
///
/// # Errors
///
/// The reason there is no split: no timed span, or a timed pass without endpoints.
pub fn span_split(
    passes: &[Pass],
    span: Option<f64>,
) -> std::result::Result<SpanSplit, &'static str> {
    let Some(span) = span else {
        return Err(
            "the frame has no timed span: no timed pass ran up to the output's end, so \
                    the passes keep their endpoints and nothing is split",
        );
    };
    let mut timed = Vec::new();
    for (index, pass) in passes.iter().enumerate() {
        if let PassState::Timed(_) = pass.state {
            let Some([begin, end]) = pass.at else {
                return Err("a timed pass has no recorded endpoints, so the span is not split");
            };
            let cut = [begin.clamp(0.0, span), end.clamp(0.0, span)];
            timed.push((index, pass.name.as_str(), [begin, end], cut));
        }
    }
    let mut edges: Vec<f64> = timed
        .iter()
        .flat_map(|(_, _, _, [begin, end])| [*begin, *end])
        .chain([0.0, span])
        .collect();
    edges.sort_by(f64::total_cmp);
    edges.dedup();
    let mut split = SpanSplit {
        span,
        passes: timed
            .iter()
            .map(|(index, _, [begin, end], [cut_begin, cut_end])| PassSplit {
                index: *index,
                alone: 0.0,
                outside: (end - begin) - (cut_end - cut_begin),
            })
            .collect(),
        shared: Vec::new(),
        uncovered: 0.0,
    };
    for piece in edges.windows(2) {
        let [from, to] = [piece[0], piece[1]];
        let running: Vec<usize> = timed
            .iter()
            .enumerate()
            .filter(|(_, (_, _, _, [begin, end]))| *begin <= from && to <= *end)
            .map(|(slot, _)| slot)
            .collect();
        let length = to - from;
        match running.as_slice() {
            [] => split.uncovered += length,
            [one] => split.passes[*one].alone += length,
            many => {
                let names: Vec<String> =
                    many.iter().map(|slot| timed[*slot].1.to_owned()).collect();
                match split.shared.iter_mut().find(|(shared, _)| *shared == names) {
                    Some((_, ns)) => *ns += length,
                    None => split.shared.push((names, length)),
                }
            }
        }
    }
    Ok(split)
}

fn sprites(completed: &Completed) -> Value {
    let output = u64::from(completed.extent[0]) * u64::from(completed.extent[1]);
    let Some(sprites) = completed.sprites else {
        return json!({"state": "unavailable", "reason": "the frame drew no sprite pass"});
    };
    // The sprite pass measures coverage only for frames that requested timing.
    let measured = !matches!(completed.gpu, None | Some(Gpu::NotRequested));
    let mut section = json!({
        "world_rows": sprites.world_rows,
        "frame_rows": sprites.frame_rows,
        "draws": sprites.draws,
        "shaded_pixels": measured.then_some(sprites.shaded_pixels),
        "output_pixels": output,
        "pending_sheet_rows": sprites.pending_sheet_rows,
        "missing_frame_rows": sprites.missing_frame_rows,
        "interface_dropped_rows": completed.interface_dropped_rows,
        "uploads": {
            "world_rows": sprites.world_upload_rows,
            "world_bytes": sprites.world_upload_bytes,
            "order_bytes": sprites.order_upload_bytes,
            "records": completed.uploaded_rows,
            "bytes": completed.uploaded_bytes,
        },
    });
    if !measured {
        section["shaded_pixels_reason"] = json!(
            "the sprite pass measures coverage only in frames that request timing; start costs with gpu"
        );
    }
    section
}

fn memory(bound: &Bound, completed: &Completed) -> Value {
    let mut sheets: Vec<&Sheet> = Vec::with_capacity(bound.sheets.len());
    for sheet in &bound.sheets {
        if !sheets.iter().any(|kept| kept.name == sheet.name) {
            sheets.push(sheet);
        }
    }
    let matched = match (bound.publication, completed.sheet_generation) {
        (Some(bound), Some(drawn)) => bound == drawn,
        (None, None) => true,
        _ => false,
    };
    if !matched {
        return json!({
            "state": "unavailable",
            "reason": "residency published other sheets between this frame and its binding",
        });
    }
    json!({
        "kind": "logical bytes of the game's own 2D content",
        "publication": bound.publication,
        "sheets": sheets.iter().map(|sheet| json!({
            "name": sheet.name,
            "pages": sheet.pages,
            "extent": sheet.extent,
            "format": sheet.format,
            "bytes": sheet.bytes,
        })).collect::<Vec<_>>(),
        "sheet_bytes": sheets.iter().map(|sheet| sheet.bytes).sum::<u64>(),
        "row_storage_bytes": bound.row_storage_bytes,
    })
}
