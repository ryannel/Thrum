use std::{
    error::Error,
    sync::{Arc, Mutex, mpsc},
    time::Duration,
};

use thrum_app::sky::{
    ControlId, Controls, Display, Edited, SceneControls, SkyGame, Slider, Text, Value,
};
use thrum_sea::{ForcingField, PreparedForcing};
use thrum_sea_model::{Forcing, GRAVITY, SeaError, Spectrum, Swell};
use thrum_water_model::{ShelterEnergies, WaterError};

#[cfg(target_arch = "wasm32")]
mod web_worker;
#[cfg(target_arch = "wasm32")]
use web_worker::Transport;
#[cfg(target_arch = "wasm32")]
pub use web_worker::prepare_water_forcing;

use crate::{SharedMap, island::Wind};

const PRESETS: [Wind; 5] = [
    Wind::Calm,
    Wind::Breeze,
    Wind::Trade,
    Wind::Strong,
    Wind::Gale,
];
const NAMES: &[&str] = &["calm", "breeze", "trade", "strong", "gale", "custom"];
const KEYS: [&str; 7] = [
    "wind.preset",
    "wind.speed",
    "wind.direction",
    "swell.height",
    "swell.period",
    "swell.direction",
    "sea.stage",
];
const RESPONSE_SECONDS: f64 = 0.85;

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

/// The route selects the authored preset interpretation and the fixed wave basis.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Route {
    OpenSea,
    HighLakeCraft,
}

impl Route {
    pub(super) fn spectrum(self, target: Target, forcing: &Forcing) -> Result<Spectrum, SeaError> {
        let mut spectrum = Spectrum::build(forcing)?;
        if self == Self::HighLakeCraft {
            // Reserve the authored identities across the whole live range.
            // Their phases put the crest group at the inspection station at 10 s.
            let band = &mut spectrum.cascades[0];
            let step = std::f64::consts::TAU / band.length();
            for (lattice, power) in [([65, -9], 0.0060), ([68, 8], 0.0042), ([58, 22], 0.0031)] {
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

    pub(super) fn shelter(
        self,
        target: Target,
        forcing: &Forcing,
        spectrum: &Spectrum,
    ) -> Result<Option<[ShelterEnergies; 2]>, WaterError> {
        if self == Self::OpenSea {
            return Ok(None);
        }
        let [lake, pond] = crate::island::ISLAND_BASIN_FETCH;
        let mut lake = ShelterEnergies::prepare(forcing, lake)?;
        if target == Target::Named(Wind::Trade) {
            // The authored outer cascade belongs to the lake itself. Use the
            // represented power on both sides of its unit-gain ratio.
            let [mut local, mut exposed] = lake.variances();
            let power = spectrum.cascades[0].variance();
            local[1] = power;
            exposed[1] = power;
            lake = ShelterEnergies::from_variances([local, exposed])?;
        }
        Ok(Some([lake, ShelterEnergies::prepare(forcing, pond)?]))
    }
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
        model.set_edit_resolver(move |model, edits| controls.resolve(model, edits));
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

#[derive(Clone, Copy)]
struct Request {
    revision: u64,
    target: Target,
    sea_stage: f32,
}

struct PreparedTarget {
    sea: PreparedForcing,
    shelter: Option<[ShelterEnergies; 2]>,
}

type Prepared = Result<PreparedTarget, String>;

fn prepare(route: Route, target: Target) -> Prepared {
    let forcing = target.forcing(route);
    let spectrum = route
        .spectrum(target, &forcing)
        .map_err(|error| error.to_string())?;
    let shelter = route
        .shelter(target, &forcing, &spectrum)
        .map_err(|error| format!("{error:?}"))?;
    let sea = prepare_spectrum(spectrum, &forcing).map_err(|error| error.to_string())?;
    Ok(PreparedTarget { sea, shelter })
}

pub(super) fn prepare_spectrum(
    spectrum: Spectrum,
    forcing: &Forcing,
) -> Result<PreparedForcing, thrum_sea::ForcingError> {
    let (z, x) = forcing.wind_direction.sin_cos();
    PreparedForcing::new(spectrum)?.with_wind([x, z].map(|axis| axis * forcing.wind_speed))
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
    transport: Transport,
    ready: mpsc::Receiver<Prepared>,
    in_flight: Option<(Request, bool)>,
    pending: Option<Request>,
}

impl Worker {
    fn new(route: Route, basis: &PreparedForcing) -> Result<Self, Box<dyn Error>> {
        let (responses, ready) = mpsc::channel();
        let transport = Transport::new(route, basis, responses)?;
        Ok(Self {
            transport,
            ready,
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

    fn start_pending(&mut self) {
        if self.in_flight.is_none()
            && let Some(request) = self.pending.take()
        {
            if self.transport.send(request.target) {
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

    fn take_ready(&mut self) -> Option<(Request, Prepared)> {
        let result = match self.ready.try_recv() {
            Ok(prepared) => prepared,
            Err(mpsc::TryRecvError::Empty) => return None,
            Err(mpsc::TryRecvError::Disconnected) => {
                Err("forcing preparation worker stopped".into())
            }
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

pub(super) type SharedField = Arc<Mutex<Option<ForcingField>>>;

pub(super) fn install(
    game: SkyGame,
    controls: WindControls,
    sea_stage: Slider,
    initial: Wind,
    initial_spectrum: PreparedForcing,
    field: SharedField,
    map: SharedMap,
) -> Result<SkyGame, Box<dyn Error>> {
    let pending = Arc::new(Mutex::new(None));
    let accepted = Arc::clone(&pending);
    let mut worker = Worker::new(controls.route, &initial_spectrum)?;
    let mut current = Target::Named(initial);
    let mut committed_revision = 0;
    let mut initial_spectrum = Some(initial_spectrum);
    let mut source = None;
    let game = game.with_scene_controls(&KEYS, move |snapshot, _| {
        *accepted.lock().expect("water edits") = Some(Request {
            target: controls.target(snapshot),
            revision: snapshot.revision(),
            sea_stage: snapshot.number(sea_stage).expect("registered sea stage"),
        });
    })?;
    Ok(
        game.with_fixed_update_endpoint(move |endpoint, step: Duration| {
            let mut field = field.lock().expect("committed sea field");
            let request = pending.lock().expect("water edits").take();
            if let Some(initial) = initial_spectrum.take() {
                *field = Some(
                    ForcingField::new(endpoint, 0, initial, step, 12, RESPONSE_SECONDS)
                        .expect("validated initial sea field"),
                );
            }
            let field = field.as_mut().expect("seeded sea field");
            if source.is_some_and(|old| old != (endpoint.epoch, endpoint.timeline)) {
                worker.invalidate();
                committed_revision = field.latest().revision().max(committed_revision);
                if let Err(error) = field.restore(endpoint) {
                    report(&error.to_string());
                }
            }
            source = Some((endpoint.epoch, endpoint.timeline));
            if let Some(request) = request {
                if request.target == current {
                    committed_revision = request.revision;
                    worker.pending = None;
                    publish_stage(&map, request.sea_stage);
                } else {
                    worker.request(request);
                }
            }
            if let Some((request, result)) = worker.take_ready()
                && request.revision > committed_revision
            {
                match result.and_then(|target| {
                    debug_assert!(target.shelter.is_none(), "only the exposed sea runs live");
                    field
                        .commit(endpoint, request.revision, target.sea, RESPONSE_SECONDS)
                        .map_err(|error| error.to_string())
                }) {
                    Ok(_) => {
                        current = request.target;
                        committed_revision = request.revision;
                        publish_stage(&map, request.sea_stage);
                    }
                    Err(error) => report(&error),
                }
            }
            worker.start_pending();
        }),
    )
}

fn publish_stage(map: &SharedMap, stage: f32) {
    map.lock()
        .expect("sea map")
        .set_stage(0, f64::from(stage))
        .expect("bounded sea stage");
}

#[cfg(test)]
mod tests;
