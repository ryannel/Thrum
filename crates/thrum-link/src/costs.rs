//! What one submitted frame cost, joined by its capture session and submission.
//!
//! A 2D game, a 3D game and an engine scene fill in the same report. Each has the host's stages and
//! the graph's passes; a 2D frame adds its sprites and sheets, and a 3D one its systems, culling,
//! the choices the renderer made and memory by owner. A number the frame did not have is replaced
//! by the reason.
//!
//! The recorder keeps a short ring of pictured submissions while an agent has asked for frame
//! costs. Each entry is bound when the host submits the pictured frame (the rule times of the
//! ticks that call committed, the sheets the frame bound and the declared passes), and completed
//! when that submission's frame sample arrives, in whatever order samples complete. A report is
//! built only when asked for, from those two halves of one submission and nothing else.
//!
//! Host time and GPU time are different clocks: the report never adds one into the other.

use std::{collections::VecDeque, error::Error, fmt};

use serde_json::{Value, json};

/// Version of the report's JSON shape.
pub const SCHEMA: &str = "thrum.frame_costs/1";

/// Pictured submissions retained for a later read.
pub const RETAINED: usize = 8;

const NO_CULLING: &str =
    "the 2D sprite pass draws every accepted row and has no culling stage to count";
const NO_3D: &str = "a 2D scene draws no 3D content";
const NOT_COUNTED: &str = "the report keeps no count of these; their passes are under `gpu` and their time under `systems`";
const NO_SPRITES: &str = "the frame drew no sprite pass";

/// Why a report was refused.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum CostsError {
    /// The session was pictured before the oldest one still kept.
    Expired {
        /// The session asked for.
        session: u64,
    },
    /// No picture was taken with costs under this session.
    Unknown {
        /// The session asked for.
        session: u64,
    },
    /// The session pictured another submission.
    OtherSubmission {
        /// The session asked for.
        session: u64,
        /// The submission it pictured.
        pictured: u64,
        /// The submission asked for.
        asked: u64,
    },
    /// The picture and the host disagree about which submission was pictured.
    Mismatch {
        /// The submission the picture shows.
        pictured: u64,
        /// The submission the host bound.
        bound: u64,
    },
}

impl fmt::Display for CostsError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Expired { session } => write!(
                formatter,
                "session {session} has expired: the game keeps the last {RETAINED} pictured submissions"
            ),
            Self::Unknown { session } => write!(
                formatter,
                "session {session} is unknown: take a picture after starting frame costs"
            ),
            Self::OtherSubmission {
                session,
                pictured,
                asked,
            } => write!(
                formatter,
                "session {session} pictured submission {pictured}, not {asked}"
            ),
            Self::Mismatch { pictured, bound } => write!(
                formatter,
                "the picture shows submission {pictured}, the host bound submission {bound}"
            ),
        }
    }
}

impl Error for CostsError {}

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

/// GPU time by the system that spent it, over one submission's timed span.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Systems {
    /// The span the parts below add up to.
    pub span_ns: f64,
    /// Time each system had the GPU to itself, by name.
    pub alone: Vec<(String, f64)>,
    /// Time two or more systems shared, by their names.
    pub shared: Vec<(Vec<String>, f64)>,
    /// Time in a pass that names no owner.
    pub unowned_ns: f64,
    /// Time inside the span when no timed pass ran.
    pub idle_ns: f64,
}

/// What camera culling kept, out of the instances it judged.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Culled {
    /// Active instances judged.
    pub judged: u32,
    /// Instances drawn.
    pub drawn: u32,
    /// Instances drawn first, into depth alone.
    pub depth_first: u32,
}

/// One choice the renderer made: what the scene asked for, what draws it and why they differ.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Choice {
    /// What was chosen, such as culling or contact shading.
    pub part: String,
    /// What the scene asked for.
    pub asked: String,
    /// What the device draws.
    pub chosen: String,
    /// Why the choice is not what was asked for.
    pub why: Option<String>,
}

/// GPU memory one owner holds.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Held {
    /// Who holds it, such as `targets` or `water`.
    pub owner: String,
    /// Its named parts, in bytes.
    pub parts: Vec<(String, u64)>,
    /// What the parts leave out, or why there are none.
    pub missing: Option<String>,
}

impl Held {
    /// The bytes of every part.
    #[must_use]
    pub fn bytes(&self) -> u64 {
        self.parts.iter().map(|(_, bytes)| bytes).sum()
    }
}

/// What the host knew about a 3D scene when it submitted the frame.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Scene {
    /// The renderer's choices.
    pub choices: Vec<Choice>,
    /// Memory by owner.
    pub memory: Vec<Held>,
    /// All memory the driver reports for the device.
    pub device_bytes: Option<u64>,
}

/// What a completed frame sample says about a 3D scene.
#[derive(Clone, Debug, PartialEq)]
pub struct Solid {
    /// GPU time by system, or why it is not known.
    pub systems: Result<Systems, String>,
    /// What culling kept, or why it was not counted.
    pub culling: Result<Culled, String>,
    /// Lamps left out where too many light one place.
    pub dropped_lights: u64,
    /// Lamps whose brightness was clamped.
    pub clamped_lights: u32,
    /// Shadow casters flattened to the edge of the shadow map.
    pub clamped_casters: u32,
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
    /// Systems and culling, for a 3D scene.
    pub solid: Option<Solid>,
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
    /// Choices and memory, for a 3D scene.
    pub scene: Option<Scene>,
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
    /// The submission the picture turned out to show, when it is not the bound one.
    mismatch: Option<u64>,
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
                entry.mismatch = Some(submission);
            }
        }
    }

    /// Build the report for one pictured submission.
    ///
    /// # Errors
    /// Refuses a session and submission this game never pictured with costs, one that has left
    /// the retained ring, and one whose picture and host binding disagree.
    pub fn report(&mut self, session: u64, submission: u64) -> Result<Value, CostsError> {
        let Some(entry) = self
            .entries
            .iter()
            .find(|entry| entry.bound.session == session)
        else {
            return Err(
                if self.newest_session.is_some_and(|newest| session <= newest) {
                    CostsError::Expired { session }
                } else {
                    CostsError::Unknown { session }
                },
            );
        };
        if entry.bound.submission != submission {
            return Err(CostsError::OtherSubmission {
                session,
                pictured: entry.bound.submission,
                asked: submission,
            });
        }
        if let Some(pictured) = entry.mismatch {
            return Err(CostsError::Mismatch {
                pictured,
                bound: entry.bound.submission,
            });
        }
        self.work += 1;
        let mut report = build(entry);
        report["observer"] = json!({"work": self.work});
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
    if completed.sprites.is_some() {
        report["sprites"] = sprites(completed);
        report["memory"] = memory(bound, completed);
        report["inapplicable"] = inapplicable(NO_3D);
        report["inapplicable"]["culling"] = NO_CULLING.into();
        return report;
    }
    report["sprites"] = json!({"state": "unavailable", "reason": NO_SPRITES});
    report["systems"] = systems(completed);
    report["culling"] = culling(completed);
    report["lights"] = completed.solid.as_ref().map_or_else(
        || missing(NO_SOLID),
        |solid| {
            json!({
                "left_out": solid.dropped_lights,
                "clamped": solid.clamped_lights,
                "clamped_shadow_casters": solid.clamped_casters,
            })
        },
    );
    report["choices"] = bound.scene.as_ref().map_or_else(
        || missing(NO_SOLID),
        |scene| scene.choices.iter().map(choice).collect(),
    );
    report["memory"] = bound.scene.as_ref().map_or_else(|| missing(NO_SOLID), held);
    report["inapplicable"] = inapplicable(NOT_COUNTED);
    report
}

const NO_SOLID: &str = "the host bound no 3D facts to this frame";

fn missing(reason: &str) -> Value {
    json!({"state": "unavailable", "reason": reason})
}

/// What the report has no section for. A 3D frame counts none of it apart.
fn inapplicable(reason: &str) -> Value {
    ["depth", "meshes", "terrain", "plants", "water", "sky"]
        .into_iter()
        .chain(
            (reason == NO_3D)
                .then_some(["shadows", "lights"])
                .into_iter()
                .flatten(),
        )
        .map(|part| (part.to_owned(), reason.into()))
        .collect::<serde_json::Map<_, _>>()
        .into()
}

fn choice(choice: &Choice) -> Value {
    json!({"part": choice.part, "asked": choice.asked, "chosen": choice.chosen, "why": choice.why})
}

/// GPU time by system, the greatest first.
fn systems(completed: &Completed) -> Value {
    let systems = match completed.solid.as_ref().map(|solid| &solid.systems) {
        None => return missing(NO_SOLID),
        Some(Err(reason)) => return missing(reason),
        Some(Ok(systems)) => systems,
    };
    let mut alone: Vec<_> = systems.alone.iter().collect();
    alone.sort_by(|left, right| right.1.total_cmp(&left.1));
    let mut shared: Vec<_> = systems.shared.iter().collect();
    shared.sort_by(|left, right| right.1.total_cmp(&left.1));
    json!({
        "clock": "GPU timestamps",
        "span_ns": systems.span_ns,
        "alone": alone.iter().map(|(system, ns)| json!({"system": system, "ns": ns})).collect::<Vec<_>>(),
        "shared": shared.iter().map(|(names, ns)| json!({"systems": names, "ns": ns})).collect::<Vec<_>>(),
        "unowned_ns": systems.unowned_ns,
        "idle_ns": systems.idle_ns,
    })
}

fn culling(completed: &Completed) -> Value {
    match completed.solid.as_ref().map(|solid| &solid.culling) {
        None => missing(NO_SOLID),
        Some(Err(reason)) => missing(reason),
        Some(Ok(kept)) => json!({
            "judged": kept.judged,
            "drawn": kept.drawn,
            "culled": kept.judged.saturating_sub(kept.drawn),
            "drawn_depth_first": kept.depth_first,
        }),
    }
}

/// Memory by owner, the greatest first. An owner without a number says why.
fn held(scene: &Scene) -> Value {
    let mut owners: Vec<_> = scene.memory.iter().collect();
    owners.sort_by_key(|held| std::cmp::Reverse(held.bytes()));
    let owned: u64 = owners.iter().map(|held| held.bytes()).sum();
    let rows: Vec<_> = owners
        .iter()
        .map(|held| {
            let mut parts: Vec<_> = held.parts.iter().collect();
            parts.sort_by_key(|(_, bytes)| std::cmp::Reverse(*bytes));
            let mut row = json!({
                "owner": held.owner,
                "bytes": (!parts.is_empty()).then(|| held.bytes()),
                "parts": parts.iter().map(|(name, bytes)| json!({"name": name, "bytes": bytes})).collect::<Vec<_>>(),
            });
            if let Some(reason) = &held.missing {
                row["reason"] = reason.as_str().into();
            }
            row
        })
        .collect();
    let mut memory = json!({
        "kind": "GPU bytes by the part of the engine that made them",
        "owners": rows,
        "owned_bytes": owned,
        "device_bytes": scene.device_bytes,
        "unowned_bytes": scene.device_bytes.map(|all| all.saturating_sub(owned)),
    });
    if scene.device_bytes.is_none() {
        memory["device_reason"] = "this device's driver reports no total".into();
    }
    memory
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
pub fn span_split(passes: &[Pass], span: Option<f64>) -> Result<SpanSplit, &'static str> {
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
        return missing(NO_SPRITES);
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
