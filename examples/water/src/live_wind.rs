use std::{
    collections::VecDeque,
    error::Error,
    sync::{Arc, Mutex, mpsc},
    time::Duration,
};

use thrum_app::sky::{
    ControlId, Controls, Display, Edited, SceneControls, SkyGame, Slider, Text, Value,
};
use thrum_render::extract::SourceTick;
use thrum_sea::PreparedForcing;
use thrum_sea_model::{Forcing, GRAVITY, SeaError, Spectrum, Swell};
use thrum_water::{FieldOverlay, LiveForcing, OverlaySelection};
use thrum_water_model::{ShelterEnergies, WaterError};

#[cfg(target_arch = "wasm32")]
mod web_worker;
#[cfg(target_arch = "wasm32")]
use web_worker::Transport;
#[cfg(target_arch = "wasm32")]
pub use web_worker::prepare_water_forcing;

use crate::{SharedMap, island::Wind};

mod replay;
use replay::PreparedSchedule;
pub(super) use replay::Run;
pub use replay::{ForcingCapture, ForcingRecording};

const PRESETS: [Wind; 5] = [
    Wind::Calm,
    Wind::Breeze,
    Wind::Trade,
    Wind::Strong,
    Wind::Gale,
];
const NAMES: &[&str] = &["calm", "breeze", "trade", "strong", "gale", "custom"];
const OVERLAYS: &[&str] = &[
    "off",
    "body",
    "depth",
    "current",
    "height",
    "interaction",
    "slope-variance",
    "foam-air",
    "foam-fresh",
    "foam-aged",
    "foam-hull",
    "breaking",
    "shore-lag",
    "shore-exposure",
    "queries",
];
const KEYS: [&str; 8] = [
    "wind.preset",
    "wind.speed",
    "wind.direction",
    "swell.height",
    "swell.period",
    "swell.direction",
    "sea.stage",
    "lake.stage",
];
const RESPONSE_SECONDS: f64 = 0.85;
const HISTORY_TICKS: u64 = 12;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Target {
    Named(Wind),
    Custom([f32; 5]),
}

impl Target {
    pub(super) fn forcing(self, route: Route) -> Forcing {
        match self {
            Self::Named(Wind::Trade) if route == Route::HighLakeCraft => Wind::Strong.forcing(),
            Self::Named(wind) => wind.forcing(),
            Self::Custom([speed, wind, height, period, direction]) => {
                let mut forcing = crate::forcing();
                forcing.wind_speed = f64::from(speed);
                forcing.wind_direction = f64::from(wind).to_radians();
                forcing.swells = if height == 0.0 {
                    Vec::new()
                } else {
                    vec![Swell {
                        significant_height: f64::from(height),
                        wavelength: GRAVITY * f64::from(period).powi(2) / std::f64::consts::TAU,
                        direction: f64::from(direction).to_radians(),
                    }]
                };
                forcing
            }
        }
    }
}

pub(super) const HIGH_LAKE_STATION: [f32; 2] = [190.0, 0.0];
const LAKE_CREST_MODES: [([i32; 2], f64); 3] =
    [([65, -9], 0.0060), ([68, 8], 0.0042), ([58, 22], 0.0031)];

/// The route selects the authored preset interpretation and the fixed wave basis.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Route {
    OpenSea,
    HighLakeCraft,
    IslandMirrors,
}

impl Route {
    fn response_seconds(self) -> f64 {
        match self {
            Self::IslandMirrors => 2.4,
            Self::OpenSea | Self::HighLakeCraft => RESPONSE_SECONDS,
        }
    }

    pub(super) fn spectrum(self, target: Target, forcing: &Forcing) -> Result<Spectrum, SeaError> {
        let mut spectrum = Spectrum::build(forcing)?;
        if self == Self::HighLakeCraft {
            // Reserve the authored identities across the whole live range.
            // Their phases put the crest group at the inspection station at 10 s.
            let band = &mut spectrum.cascades[0];
            let step = std::f64::consts::TAU / band.length();
            for (lattice, power) in LAKE_CREST_MODES {
                let [kx, kz] = lattice.map(|axis| f64::from(axis) * step);
                let omega = (9.81 * kx.hypot(kz)).sqrt();
                let [x, z] = HIGH_LAKE_STATION.map(f64::from);
                let phase = omega * 10.0 - kx * x - kz * z;
                band.set_mode(
                    lattice,
                    phase,
                    (target == Target::Named(Wind::Trade)).then_some(power),
                )?;
            }
        }
        Ok(spectrum)
    }

    fn basin_fetch(self) -> &'static [f64] {
        const ISLAND_FETCH: [f64; 3] = [
            crate::island::ISLAND_BASIN_FETCH[0],
            crate::island::ISLAND_BASIN_FETCH[1],
            crate::channel::OUTLET_FETCH,
        ];
        match self {
            Self::OpenSea => &[],
            Self::HighLakeCraft => &crate::island::ISLAND_BASIN_FETCH,
            Self::IslandMirrors => &ISLAND_FETCH,
        }
    }

    pub(super) fn shelter(
        self,
        target: Target,
        forcing: &Forcing,
        spectrum: &Spectrum,
    ) -> Result<Vec<ShelterEnergies>, WaterError> {
        let mut shelter = self
            .basin_fetch()
            .iter()
            .map(|&fetch| ShelterEnergies::prepare(forcing, fetch))
            .collect::<Result<Vec<_>, _>>()?;
        if self == Self::HighLakeCraft && target == Target::Named(Wind::Trade) {
            // The authored outer cascade belongs to the lake itself. Use the
            // represented power on both sides of its unit-gain ratio.
            let [mut local, mut exposed] = shelter[0].variances();
            let power = spectrum.cascades[0].variance();
            local[1] = power;
            exposed[1] = power;
            shelter[0] = ShelterEnergies::from_variances([local, exposed])?;
        }
        Ok(shelter)
    }
}

#[cfg(target_arch = "wasm32")]
pub(super) fn with_lake_readout(game: SkyGame, report: crate::SharedReport) -> SkyGame {
    game.with_status_readouts(move |_| {
        let report = report.lock().expect("water report");
        let Some(witness) = &report.submitted_forcing_witness else {
            return;
        };
        let Some(gains) = witness.target_gains(1) else {
            return;
        };
        let publication = &witness.publication;
        let band = &publication.transition().target().cascades[0];
        let step = std::f64::consts::TAU / band.length();
        let result = js_sys::Array::new();
        result.push(&f64::from(u32::try_from(publication.revision()).unwrap_or(u32::MAX)).into());
        for (lattice, _) in LAKE_CREST_MODES {
            let vector = lattice.map(|axis| (f64::from(axis) * step).to_bits());
            let Some(component) = band
                .components()
                .iter()
                .find(|wave| wave.wave_vector.map(f64::to_bits) == vector)
            else {
                return;
            };
            result.push(&(0.5 * component.amplitude.powi(2)).into());
        }
        for gain in gains {
            result.push(&gain.into());
        }
        drop(js_sys::Reflect::set(
            &js_sys::global(),
            &"waterLakeForcing".into(),
            &result,
        ));
    })
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "authored values fit the typed f32 controls"
)]
fn physical(wind: Wind, route: Route) -> [f32; 5] {
    let forcing = Target::Named(wind).forcing(route);
    let swell = forcing.swells.first();
    [
        forcing.wind_speed,
        forcing.wind_direction.to_degrees().rem_euclid(360.0),
        swell.map_or(0.0, |swell| swell.significant_height),
        swell.map_or(6.5, |swell| {
            (swell.wavelength * std::f64::consts::TAU / GRAVITY).sqrt()
        }),
        swell.map_or(0.0, |swell| swell.direction.to_degrees().rem_euclid(360.0)),
    ]
    .map(|value| value as f32)
}

#[derive(Clone, Copy)]
pub(super) struct WindControls {
    preset: Text,
    values: [Slider; 5],
    route: Route,
}

impl WindControls {
    pub(super) fn declare(
        model: &mut Controls,
        initial: Wind,
        route: Route,
        selection: OverlaySelection,
    ) -> Result<Self, Box<dyn Error>> {
        let name = PRESETS
            .iter()
            .position(|wind| *wind == initial)
            .expect("authored wind");
        let preset = model.text_choices(KEYS[0], "Wind preset", NAMES[name], NAMES)?;
        let [speed, heading, height, period, direction] = physical(initial, route);
        let values = [
            model
                .slider(KEYS[1], "Wind speed", 0.0..=19.0)
                .display(Display::plain(2, "m/s"))
                .default(speed)
                .add()?,
            model
                .slider(KEYS[2], "Wind direction", 0.0..=360.0)
                .display(Display::plain(2, "°"))
                .default(heading)
                .add()?,
            model
                .slider(KEYS[3], "Swell height", 0.0..=3.0)
                .display(Display::plain(2, "m"))
                .default(height)
                .add()?,
            model
                .slider(KEYS[4], "Swell period", 4.0..=18.0)
                .display(Display::plain(2, "s"))
                .default(period)
                .add()?,
            model
                .slider(KEYS[5], "Swell direction", 0.0..=360.0)
                .display(Display::plain(2, "°"))
                .default(direction)
                .add()?,
        ];
        let controls = Self {
            preset,
            values,
            route,
        };
        let overlay = OverlayControl::new(model, selection)?;
        model.set_edit_resolver(move |model, edits| {
            controls.resolve(model, edits);
            overlay.apply(model);
        });
        Ok(controls)
    }

    fn resolve(self, model: &mut Controls, edits: &[(ControlId, Edited)]) {
        let edited = |id| {
            edits
                .iter()
                .find_map(|&(key, edit)| (key == id).then_some(edit))
        };
        let mut custom = false;
        if matches!(edited(self.preset.id()), Some(Edited::Accepted(_))) {
            if let Some(named) = Wind::named(model.text_of(self.preset)) {
                for (slider, value) in self.values.into_iter().zip(physical(named, self.route)) {
                    match edited(slider.id()) {
                        None => {
                            model
                                .set(slider, value)
                                .expect("authored value fits declaration");
                        }
                        Some(Edited::Accepted(_)) => {
                            custom |= (model.get(slider) - value).abs() > 1.0e-4;
                        }
                        Some(Edited::Refused) => {}
                    }
                }
            }
        } else {
            custom = self
                .values
                .into_iter()
                .any(|slider| edited(slider.id()) == Some(Edited::Accepted(true)));
        }
        if custom {
            model
                .set_text(self.preset, "custom")
                .expect("declared wind name");
        }
    }

    fn target(self, snapshot: &SceneControls) -> Target {
        let Some(Value::Text(name)) = snapshot.value(self.preset.id()) else {
            unreachable!("registered wind preset")
        };
        Wind::named(name).map_or_else(
            || {
                Target::Custom(
                    self.values
                        .map(|value| snapshot.number(value).expect("registered wind value")),
                )
            },
            Target::Named,
        )
    }
}

pub(crate) struct OverlayControl {
    control: Text,
    selection: OverlaySelection,
}

impl OverlayControl {
    pub(crate) fn new(
        model: &mut Controls,
        selection: OverlaySelection,
    ) -> Result<Self, Box<dyn Error>> {
        let control =
            model.text_choices("water.overlay", "Water field overlay", "off", OVERLAYS)?;
        Ok(Self { control, selection })
    }

    pub(crate) fn apply(&self, model: &Controls) {
        self.selection.set(match model.text_of(self.control) {
            "body" => FieldOverlay::Body,
            "depth" => FieldOverlay::Depth,
            "current" => FieldOverlay::Current,
            "height" => FieldOverlay::Height,
            "interaction" => FieldOverlay::Interaction,
            "slope-variance" => FieldOverlay::SlopeVariance,
            "foam-air" => FieldOverlay::FoamAir,
            "foam-fresh" => FieldOverlay::FoamFresh,
            "foam-aged" => FieldOverlay::FoamAged,
            "foam-hull" => FieldOverlay::FoamHull,
            "breaking" => FieldOverlay::Breaking,
            "shore-lag" => FieldOverlay::ShoreLag,
            "shore-exposure" => FieldOverlay::ShoreExposure,
            "queries" => FieldOverlay::Queries,
            _ => FieldOverlay::Off,
        });
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Request {
    revision: u64,
    target: Target,
    stage: [f32; 2],
}

pub(super) struct PreparedTarget {
    sea: PreparedForcing,
    shelter: Vec<ShelterEnergies>,
}

type Prepared = Result<PreparedTarget, String>;

fn prepare(route: Route, target: Target) -> Prepared {
    let forcing = target.forcing(route);
    let spectrum = route
        .spectrum(target, &forcing)
        .map_err(|error| error.to_string())?;
    PreparedTarget::new(route, target, &forcing, spectrum).map_err(|error| error.to_string())
}

impl PreparedTarget {
    pub(super) fn new(
        route: Route,
        target: Target,
        forcing: &Forcing,
        spectrum: Spectrum,
    ) -> Result<Self, Box<dyn Error>> {
        let shelter = route
            .shelter(target, forcing, &spectrum)
            .map_err(|error| format!("{error:?}"))?;
        let (z, x) = forcing.wind_direction.sin_cos();
        let sea = PreparedForcing::new(spectrum)?
            .with_wind([x, z].map(|axis| axis * forcing.wind_speed))?;
        Ok(Self { sea, shelter })
    }

    fn into_parts(self) -> (PreparedForcing, Vec<(usize, ShelterEnergies)>) {
        let shelter = (1..).zip(self.shelter).collect();
        (self.sea, shelter)
    }
}

#[cfg(not(target_arch = "wasm32"))]
struct Transport(mpsc::Sender<Target>);

#[cfg(not(target_arch = "wasm32"))]
impl Transport {
    fn new(
        route: Route,
        _: &PreparedForcing,
        responses: mpsc::Sender<Prepared>,
    ) -> Result<Self, Box<dyn Error>> {
        let (work, requests) = mpsc::channel();
        std::thread::Builder::new()
            .name("prepare sea forcing".into())
            .spawn(move || {
                for target in requests {
                    if responses.send(prepare(route, target)).is_err() {
                        break;
                    }
                }
            })?;
        Ok(Self(work))
    }

    fn send(&self, target: Target) -> bool {
        self.0.send(target).is_ok()
    }
}

struct Worker {
    preparation: Preparation,
    in_flight: Option<(Request, bool)>,
    pending: Option<Request>,
}

enum Preparation {
    Worker {
        transport: Transport,
        ready: mpsc::Receiver<Prepared>,
    },
    Scheduled(Box<PreparedSchedule>),
}

impl Worker {
    fn new(
        route: Route,
        basis: &PreparedForcing,
        scheduled: Option<PreparedSchedule>,
    ) -> Result<Self, Box<dyn Error>> {
        let preparation = if let Some(scheduled) = scheduled {
            Preparation::Scheduled(Box::new(scheduled))
        } else {
            let (responses, ready) = mpsc::channel();
            let transport = Transport::new(route, basis, responses)?;
            Preparation::Worker { transport, ready }
        };
        Ok(Self {
            preparation,
            in_flight: None,
            pending: None,
        })
    }

    fn request(&mut self, request: Request) {
        if let Some((in_flight, false)) = &mut self.in_flight
            && in_flight.target == request.target
        {
            *in_flight = request;
            self.pending = None;
        } else {
            self.pending = Some(request);
        }
    }

    fn start_pending(&mut self, tick: u64) {
        if self.in_flight.is_none()
            && let Some(request) = self.pending.take()
        {
            let started = match &mut self.preparation {
                Preparation::Worker { transport, .. } => transport.send(request.target),
                Preparation::Scheduled(schedule) => schedule.start(request.target, tick),
            };
            if started {
                self.in_flight = Some((request, false));
            } else {
                report("forcing preparation worker stopped");
            }
        }
    }

    fn invalidate(&mut self) {
        self.pending = None;
        if let Some((_, obsolete)) = &mut self.in_flight {
            *obsolete = true;
        }
    }

    fn take_ready(&mut self, tick: u64) -> Option<(Request, Prepared)> {
        let result = match &mut self.preparation {
            Preparation::Worker { ready, .. } => match ready.try_recv() {
                Ok(prepared) => prepared,
                Err(mpsc::TryRecvError::Empty) => return None,
                Err(mpsc::TryRecvError::Disconnected) => {
                    Err("forcing preparation worker stopped".into())
                }
            },
            Preparation::Scheduled(schedule) => schedule.ready(tick)?,
        };
        let (request, obsolete) = self.in_flight.take()?;
        (!obsolete).then_some((request, result))
    }
}

#[expect(
    clippy::print_stderr,
    reason = "refused authored edits are reported in the app log"
)]
fn report(reason: &str) {
    eprintln!("water forcing: {reason}");
}

pub(super) type SharedField = Arc<Mutex<Option<LiveForcing>>>;

pub(super) fn install(
    game: SkyGame,
    controls: WindControls,
    stages: (Slider, Option<Slider>),
    initial: Wind,
    initial_spectrum: PreparedTarget,
    field: SharedField,
    map: SharedMap,
) -> Result<SkyGame, Box<dyn Error>> {
    install_run(
        game,
        controls,
        stages,
        initial,
        initial_spectrum,
        field,
        map,
        Run::Live(None),
    )
}

pub(super) fn install_run(
    game: SkyGame,
    controls: WindControls,
    stages: (Slider, Option<Slider>),
    initial: Wind,
    initial_spectrum: PreparedTarget,
    field: SharedField,
    map: SharedMap,
    run: Run,
) -> Result<SkyGame, Box<dyn Error>> {
    let initial = Target::Named(initial);
    let (capture, scheduled) = match run {
        Run::Live(capture) => (capture, None),
        Run::Scheduled(capture, delay) => (
            Some(capture),
            Some(PreparedSchedule::new(controls.route, delay)?),
        ),
        Run::Replay(recording, capture) => {
            return replay::install(
                game,
                recording,
                controls.route,
                initial,
                initial_spectrum,
                field,
                map,
                capture,
            );
        }
    };
    let pending = Arc::new(Mutex::new(None));
    let accepted = Arc::clone(&pending);
    let mut worker = Worker::new(controls.route, &initial_spectrum.sea, scheduled)?;
    let mut current = initial;
    let mut recent_targets = VecDeque::from([(0, current)]);
    let mut committed_revision = 0;
    let mut initial_spectrum = Some(initial_spectrum);
    let mut source = None;
    let response = controls.route.response_seconds();
    let keys = if stages.1.is_some() {
        &KEYS[..]
    } else {
        &KEYS[..7]
    };
    let game = game.with_scene_controls(keys, move |snapshot, _| {
        *accepted.lock().expect("water edits") = Some(Request {
            target: controls.target(snapshot),
            revision: snapshot.revision(),
            stage: [
                snapshot.number(stages.0).expect("registered sea stage"),
                stages
                    .1
                    .and_then(|stage| snapshot.number(stage))
                    .unwrap_or_default(),
            ],
        });
    })?;
    Ok(
        game.and_fixed_update_endpoint(move |endpoint, step: Duration| {
            let mut field = field.lock().expect("committed sea field");
            let request = pending.lock().expect("water edits").take();
            if let Some(initial) = initial_spectrum.take() {
                let (sea, shelter) = initial.into_parts();
                let initial =
                    LiveForcing::new(endpoint, sea, shelter, step, HISTORY_TICKS, response)
                        .expect("validated initial sea field");
                *field = Some(if controls.route == Route::IslandMirrors {
                    initial.with_authored_attenuation()
                } else {
                    initial
                });
                if let Some(capture) = &capture {
                    capture.record(replay::Admission {
                        source: endpoint,
                        request: Request {
                            target: current,
                            revision: 0,
                            stage: current_stages(&map),
                        },
                        response: Some(response),
                    });
                }
            }
            let field = field.as_mut().expect("seeded sea field");
            if source.is_some_and(|old| old != (endpoint.epoch, endpoint.timeline)) {
                worker.invalidate();
                if let Err(error) = field.restore(endpoint) {
                    report(&error.to_string());
                } else {
                    let revision = field.revision();
                    recent_targets.retain(|(saved, _)| *saved <= revision);
                    current = recent_targets.back().expect("restored target").1;
                    if let Some(restored) = field.map_at(endpoint) {
                        *map.lock().expect("restored water map") = restored.clone();
                    }
                }
            }
            source = Some((endpoint.epoch, endpoint.timeline));
            if let Some(request) = request.filter(|request| request.revision > committed_revision) {
                if request.target == current {
                    committed_revision = request.revision;
                    worker.pending = None;
                    let changed = publish_stages(&map, request.stage, stages.1.is_some());
                    if let Some(capture) = &capture
                        && changed
                    {
                        capture.record(replay::Admission {
                            source: endpoint,
                            request,
                            response: None,
                        });
                    }
                } else {
                    worker.request(request);
                }
            }
            if let Some((request, result)) = worker.take_ready(endpoint.tick)
                && request.revision > committed_revision
            {
                match result
                    .and_then(|target| commit_target(field, endpoint, request, target, response))
                {
                    Ok(()) => {
                        current = request.target;
                        committed_revision = request.revision;
                        recent_targets.push_back((request.revision, current));
                        if recent_targets.len()
                            > usize::try_from(HISTORY_TICKS + 1).expect("bounded history")
                        {
                            recent_targets.pop_front();
                        }
                        publish_stages(&map, request.stage, stages.1.is_some());
                        if let Some(capture) = &capture {
                            capture.record(replay::Admission {
                                source: endpoint,
                                request,
                                response: Some(response),
                            });
                        }
                    }
                    Err(error) => report(&error),
                }
            }
            field.record_map(endpoint, &map.lock().expect("published water map"));
            worker.start_pending(endpoint.tick);
        }),
    )
}

fn commit_target(
    field: &mut LiveForcing,
    endpoint: SourceTick,
    request: Request,
    target: PreparedTarget,
    response_seconds: f64,
) -> Result<(), String> {
    let (sea, shelter) = target.into_parts();
    field
        .commit(endpoint, request.revision, sea, shelter, response_seconds)
        .map_err(|error| error.to_string())
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "the authored stages are typed f32 values"
)]
fn current_stages(map: &SharedMap) -> [f32; 2] {
    let map = map.lock().expect("water map");
    [0, 1].map(|id| map.body(id).map_or(0.0, |body| body.stage.value as f32))
}

fn publish_stages(map: &SharedMap, stages: [f32; 2], lake: bool) -> bool {
    let mut map = map.lock().expect("water map");
    let stages = &stages[..=usize::from(lake)];
    if stages.iter().enumerate().any(|(id, &stage)| {
        map.body(id)
            .expect("stage-controlled body")
            .stage
            .value
            .to_bits()
            != f64::from(stage).to_bits()
    }) {
        let values: Vec<_> = (0..)
            .map_while(|id| {
                let body = map.body(id)?;
                Some(
                    stages
                        .get(id)
                        .map_or(body.stage.value, |&stage| f64::from(stage)),
                )
            })
            .collect();
        *map = map.sample_stages(&values).expect("bounded water stages");
        return true;
    }
    false
}

#[cfg(test)]
mod tests;
