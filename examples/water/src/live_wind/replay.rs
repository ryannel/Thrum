//! Records the fixed tick that admitted a physical cause and ignores host preparation on replay.

use std::{
    collections::VecDeque,
    error::Error,
    sync::{Arc, Mutex},
};

use thrum_app::sky::SkyGame;
use thrum_render::extract::SourceTick;
use thrum_water::{
    LiveForcing,
    query::{BodyQuery, LiveFallback, QueryMailbox, QueryPoint},
};

use super::{
    HISTORY_TICKS, PRESETS, Prepared, PreparedTarget, Request, Route, SharedField, SharedMap,
    Target, commit_target, prepare, publish_stages,
};

#[derive(Clone, Copy, Debug)]
pub(super) struct Admission {
    pub(super) source: SourceTick,
    pub(super) request: Request,
    pub(super) response: Option<f64>,
}

/// An opaque copy of one high-lake control recording, in admission order.
#[derive(Clone, Debug)]
pub struct ForcingRecording {
    route: Route,
    entries: Vec<Admission>,
    station: Vec<(u64, LiveFallback)>,
    query_dispatches: u64,
}

impl ForcingRecording {
    /// Effective tick and control revision of each admitted cause, starting at tick zero.
    pub fn revisions(&self) -> impl Iterator<Item = (u64, u64)> + '_ {
        self.entries
            .iter()
            .map(|entry| (entry.source.tick, entry.request.revision))
    }

    /// Counted CPU fallback samples at the fixed craft station, in tick order.
    pub fn station_samples(&self) -> impl Iterator<Item = (u64, LiveFallback)> + '_ {
        self.station.iter().copied()
    }

    /// Query batches submitted while observing this recording.
    #[must_use]
    pub fn query_dispatches(&self) -> u64 {
        self.query_dispatches
    }

    /// Check physical causes and ticks across recordings from distinct world instances.
    #[must_use]
    pub fn same_causes(&self, other: &Self) -> bool {
        self.route == other.route
            && self
                .entries
                .iter()
                .map(|entry| (entry.source.tick, entry.request, entry.response))
                .eq(other
                    .entries
                    .iter()
                    .map(|entry| (entry.source.tick, entry.request, entry.response)))
    }
}

/// Opt-in readout for the high-lake control route's physical publications.
#[derive(Clone)]
pub struct ForcingCapture(Arc<Mutex<ForcingRecording>>);

impl ForcingCapture {
    pub(in crate::live_wind) fn record(&self, admission: Admission) {
        self.0
            .lock()
            .expect("water recording")
            .entries
            .push(admission);
    }

    pub(crate) fn high_lake() -> Self {
        Self(Arc::new(Mutex::new(ForcingRecording {
            route: Route::HighLakeCraft,
            entries: Vec::new(),
            station: Vec::new(),
            query_dispatches: 0,
        })))
    }

    /// Take a copy of the causes admitted so far. The live route can keep recording.
    /// # Panics
    /// Panics if the recorder lock was poisoned.
    #[must_use]
    pub fn snapshot(&self) -> ForcingRecording {
        self.0.lock().expect("water recording").clone()
    }

    pub(crate) fn station(self, game: SkyGame, mailbox: QueryMailbox, point: [f32; 2]) -> SkyGame {
        game.and_fixed_update_endpoint(move |source, step| {
            drop(mailbox.drain(source, step));
            let before = mailbox.stats().unavailable;
            if let Some(fallback) = mailbox.live_fallback(source, step, point.map(f64::from)) {
                assert!(mailbox.stats().unavailable > before);
                let mut record = self.0.lock().expect("water station recording");
                record.station.push((source.tick, fallback));
                record.query_dispatches = mailbox.stats().dispatches;
            }
            mailbox.post(
                source,
                vec![BodyQuery {
                    id: 0,
                    generation: 0,
                    points: vec![QueryPoint {
                        position: point,
                        radius: 0.0,
                        use_tick: source.tick.saturating_add(1),
                    }],
                }],
            );
        })
    }
}

pub(crate) enum Run {
    Live(Option<ForcingCapture>),
    Scheduled(ForcingCapture, [u64; 3]),
    Replay(ForcingRecording, ForcingCapture),
}

impl Run {
    pub(crate) fn capture(&self) -> Option<ForcingCapture> {
        match self {
            Self::Live(capture) => capture.clone(),
            Self::Scheduled(capture, _) | Self::Replay(_, capture) => Some(capture.clone()),
        }
    }
}

pub(super) struct PreparedSchedule {
    targets: Vec<(Target, PreparedTarget)>,
    delays: std::array::IntoIter<u64, 3>,
    current: Option<(u64, Prepared)>,
}

impl PreparedSchedule {
    pub(super) fn new(route: Route, delays: [u64; 3]) -> Result<Self, String> {
        let targets = PRESETS
            .into_iter()
            .map(|wind| {
                let target = Target::Named(wind);
                prepare(route, target).map(|prepared| (target, prepared))
            })
            .collect::<Result<_, _>>()?;
        Ok(Self {
            targets,
            delays: delays.into_iter(),
            current: None,
        })
    }

    pub(super) fn start(&mut self, target: Target, tick: u64) -> bool {
        let (Some(delay), Some(index)) = (
            self.delays.next(),
            self.targets
                .iter()
                .position(|(candidate, _)| *candidate == target),
        ) else {
            return false;
        };
        let (_, target) = self.targets.swap_remove(index);
        self.current = Some((tick.saturating_add(delay), Ok(target)));
        true
    }

    pub(super) fn ready(&mut self, tick: u64) -> Option<Prepared> {
        if self
            .current
            .as_ref()
            .is_some_and(|(ready, _)| *ready <= tick)
        {
            return self.current.take().map(|(_, target)| target);
        }
        None
    }
}

pub(super) fn install(
    game: SkyGame,
    recording: ForcingRecording,
    route: Route,
    initial: Target,
    initial_spectrum: PreparedTarget,
    field: SharedField,
    map: SharedMap,
    capture: ForcingCapture,
) -> Result<SkyGame, Box<dyn Error>> {
    let mut entries = recording.entries.into_iter();
    let first = entries.next().ok_or("missing tick-zero forcing")?;
    if recording.route != route
        || first.source.tick != 0
        || first.request.revision != 0
        || first.request.target != initial
    {
        return Err("recorded startup does not match the prepared route".into());
    }
    let response = first
        .response
        .ok_or("tick zero requires a forcing response")?;
    let mut prior = first;
    let mut prepared = VecDeque::new();
    for admission in entries {
        if admission.source.epoch != first.source.epoch
            || admission.source.timeline != first.source.timeline
            || admission.source.tick < prior.source.tick
            || admission.request.revision <= prior.request.revision
            || (admission.response.is_none() && admission.request.target != prior.request.target)
        {
            return Err("invalid recorded admission order or target".into());
        }
        let target = admission
            .response
            .map(|response| {
                prepare(route, admission.request.target).map(|target| (target, response))
            })
            .transpose()?;
        prepared.push_back((admission, target));
        prior = admission;
    }
    let mut initial = Some(initial_spectrum);
    Ok(game.and_fixed_update_endpoint(move |source, step| {
        let mut field = field.lock().expect("replayed sea field");
        if let Some(initial) = initial.take() {
            let (sea, shelter) = initial.into_parts();
            *field = Some(
                LiveForcing::new(source, sea, shelter, step, HISTORY_TICKS, response)
                    .expect("validated replay startup"),
            );
            publish_stages(&map, first.request.stage, route == Route::HighLakeCraft);
            capture.record(Admission { source, ..first });
        }
        let field = field.as_mut().expect("seeded replay field");
        while prepared
            .front()
            .is_some_and(|(next, _)| next.source.tick == source.tick)
        {
            let (admission, target) = prepared.pop_front().expect("scheduled admission");
            if let Some((target, response)) = target {
                commit_target(field, source, admission.request, target, response)
                    .expect("validated replay target");
            }
            publish_stages(&map, admission.request.stage, route == Route::HighLakeCraft);
            capture.record(Admission {
                source,
                ..admission
            });
        }
        field.record_map(source, &map.lock().expect("replayed water map"));
    }))
}
