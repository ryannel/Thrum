//! Survey the same forcing and sight lines as the weather passage tap.
//! Usage: cargo run --release -p water-scene --example weather_survey -- ridge 2700 30
use serde_json::{Value, json};
use std::error::Error;
use thrum_cloud_model::{Condensate, Deck, Front, FrontFrame, State};
use thrum_clouds::front_extinction;
use water_scene::clouds::passage::{Passage, Survey};

type Result<T> = std::result::Result<T, Box<dyn Error>>;
const STEP: f64 = 0.016_666_667;

fn describe(take: Passage) -> Value {
    let f = take.forcing();
    let a = f.air;
    let p = f.parameters;
    let mut observation = json!({
        "seed":f.seed,"station_m":f.station,"age_s":take.start(),
        "wind_m_s":p.wind,"rate":p.time_scale,"coverage":p.coverage,"kind":p.kind,
        "air":{"temperature_c":a.temperature,"dew_point_c":a.dew_point,"lapse_k_km":a.lapse_rate,
               "cap_m":a.cap,"shear_m_s":a.shear},
        "trigger_s":f.trigger,
        "pool":f.pool.map(|s|json!({"origin_m":s.origin,"direction":s.direction,
            "depth_m":s.depth,"deficit_k":s.deficit})),
        "ice":f.ice.map(|s|json!({"centre_m":s.centre,"radius_m":s.radius,"depth_m":s.depth,
            "smooth_column_fraction":f.smooth_columns,"water_g_m2":s.water_path,"shear_m_s":s.shear,"buoyancy":s.buoyancy})),
        "middle":f.middle.map(|s|json!({"altitude_m":s.altitude,"depth_m":s.depth,
            "deficit_k":s.deficit,"buoyancy":s.buoyancy,"wind_m_s":s.wind})),
        "wedge":f.wedge.map(|s|json!({"normal":s.normal,"offset_m":s.offset,"speed_m_s":s.speed,
            "slope":s.slope,"ceiling_m":s.ceiling,"below":s.below})),
        "inversion":f.inversion.map(|s|json!({"depth_m":s.depth,"cooling_k":s.cooling,
            "sunrise_s":s.sunrise,"heat_w_m2":s.heat})),
        "marine":f.marine.map(|s|json!({"depth_m":s.depth,"inland":s.inland,"coast_m":s.coast,
            "heat_w_m2":s.heat,"contrast_w_m2":s.contrast,"shear_m_s":s.shear})),
        "upper_ridge":f.upper_ridge.map(|s|json!({"level_m":s.level,"deficit_k":s.deficit})),
        "ridge":f.ridge.map(|s|json!({"summit_m":s.summit,"across":s.across,"foot_m":s.elevation,
            "height_m":s.height,"width_m":s.width,"length_m":s.length,"level_m":s.level,
            "supply_m":s.supply})),
    });
    if let Some(hour) = take.solar_epoch() {
        observation["solar_epoch_h"] = json!(hour);
    }
    if let Some((source, fetch)) = f.surface {
        use thrum_cloud_model::MistSurface;
        observation["surface"] = match source {
            MistSurface::Water(t) => json!({"water_c":t,"fetch_m":fetch}),
            MistSurface::Ground(d) => json!({"deficit_k":d,"fetch_m":fetch}),
        };
    }
    if let Some(next) = f.change {
        observation["change"] = json!({"tick":next.tick, "response_s":next.response,
            "wind_m_s":next.wind,"temperature_c":next.inflow.temperature,
            "dew_point_c":next.inflow.dew_point});
    }
    observation
}

struct Air<'a> {
    field: &'a FrontFrame,
    top: f64,
    spacing: f64,
    broad: bool,
    deep: bool,
}

impl<'a> Air<'a> {
    fn new(source: &Front, field: &'a FrontFrame) -> Self {
        let mut top = source.bounds()[1][1] + field.origin()[1];
        if let Some(ice) = field.cirrus() {
            top = top.max(ice.origin()[1]);
        }
        if let Some(layer) = field.mixed_layer() {
            top = top.max(layer.origin()[1] + layer.limits()[1]);
        }
        let mut spacing = 30.0_f64;
        if let Some(layer) = field.deck() {
            let depth = layer.depth_scale();
            if depth > 0.0 {
                spacing = spacing.min((depth / 20.).max(1.));
            }
        }
        Self {
            field,
            top,
            spacing,
            deep: source.has_cold_pool(),
            broad: field
                .deck()
                .is_some_and(|deck| deck.width() > 2. * deck.linear_radius()),
        }
    }

    fn path(&self, point: [f64; 3], direction: [f64; 3], distance: f64) -> Result<f64> {
        let mut tau = 0.;
        let bend = if self.broad {
            let radius = f64::from(thrum_render::atmosphere::PLANET_RADIUS_METRES);
            (direction[0].powi(2) + direction[2].powi(2)) / (2. * radius)
        } else {
            0.
        };
        let mut at = 0.;
        while at < distance && tau < 40. {
            let end = (at + self.spacing).min(distance);
            let centre = f64::midpoint(at, end);
            let mut location = std::array::from_fn(|i| point[i] + centre * direction[i]);
            location[1] += bend * centre * centre;
            tau += front_extinction(self.field, location)? * (end - at);
            at = end;
        }
        Ok(tau.min(40.0))
    }

    fn column(&self, point: [f64; 3], eye: [f64; 3], sun: [f64; 3]) -> Result<Value> {
        let [x, y, z] = point;
        let mut bounds: [Vec<[f64; 2]>; 3] = std::array::from_fn(|_| Vec::new());
        let mut maxima = [0.0_f64; 3];
        let mut h = y;
        while h < self.top {
            let values = self.field.concentrations([x, h, z])?;
            for i in 0..3 {
                maxima[i] = maxima[i].max(values[i]);
                if values[i] > 0.001 {
                    if let Some(range) = bounds[i].last_mut()
                        && (h - range[1]) < 1.5 * self.spacing
                    {
                        range[1] = h;
                    } else {
                        bounds[i].push([h, h]);
                    }
                }
            }
            h += self.spacing;
        }
        let delta = glam::DVec3::from(point) - glam::DVec3::from(eye);
        let through = self.path(eye, delta.normalize_or_zero().to_array(), delta.length())?;
        // On the extensive decks an elevated receiver can still see
        // the Sun after it has set at the beach.
        let r = f64::from(thrum_render::atmosphere::PLANET_RADIUS_METRES);
        let dip = (y.max(0.) * (2. * r + y)).sqrt() / (r + y);
        let solar = if self.broad && sun[1] > -dip {
            let distance = if sun[1] > 0. {
                ((self.top - y) / sun[1]).clamp(0., Deck::PATH_LIMIT)
            } else {
                Deck::PATH_LIMIT
            };
            Some(self.path(point, sun, distance)?)
        } else if sun[1] > 0. {
            Some(self.path(point, sun, ((self.top - y) / sun[1]).clamp(0., 90_000.))?)
        } else {
            None
        };
        let at = self.field.concentrations(point)?;
        Ok(
            json!({"point_m":point,"local":at,"peak":maxima,"ranges_m":bounds,
            "cloud_tau_to_eye":through,"cloud_tau_to_sun":solar,
            "direct_fraction":solar.map_or(0.,|tau|(-tau).exp())}),
        )
    }

    // Midpoints of 100 m layers. Empty samples at either end of
    // the cell's life are part of the survey as well.
    fn storm(&self) -> Result<Vec<[f64; 3]>> {
        (0..)
            .map(|k| 100. * f64::from(k) + 50.)
            .take_while(|&h| h <= self.top)
            .map(|h| Ok(self.field.parcel_maxima(h)?))
            .collect()
    }

    fn read(&self, weather: &State, trail: &Survey) -> Result<Value> {
        let tick = weather.tick();
        let sky = trail.sky(tick, 0.);
        let camera = sky.camera;
        let eye = camera.position.map(f64::from);
        let sun = sky.toward_sun().map(f64::from);
        let [near, shoulder, far] = trail.landmarks.map(|p| p.map(f64::from));
        let parcels = self.field.parcels();
        let count = [Condensate::Cloud, Condensate::Ice, Condensate::Rain].map(|kind| {
            parcels
                .iter()
                .filter(|p| p.phase == kind && p.concentration > 0.001)
                .count()
        });
        let release = self.field.cirrus().map(|ice| {
            json!({"top_m":ice.origin(),"depth_m":ice.depth(),
            "tau":ice.optical_depth(),"fall_lag_m":ice.lag(),"smooth_column_fraction":ice.smooth_column_fraction()})
        });
        let air = self.field.mixed_layer().map(|layer| {
            json!({"origin_m":layer.origin(),
            "bounds_m":layer.limits(),"rise_m":layer.rise()})
        });
        let nose = self.field.origin();
        let mut reading = json!({"tick":tick,"age_s":weather.time(),"travel_m":weather.travel(),
            "wind_m_s":weather.parameters().wind,
            "camera":{"target_m":camera.target,"vertical_fov_deg":camera.vertical_fov_degrees},
            "sun":{"direction":sun,"elevation_deg":sky.sun_elevation_degrees,"azimuth_deg":sky.sun_azimuth_degrees},
            "origin_m":nose,"parcels":count,
            "storm_100m":self.deep.then(|| self.storm()).transpose()?,"crystals":release,"mixed":air,"spacing_m":self.spacing,
            "eye":self.column(eye,eye,sun)?,"shoulder":self.column(shoulder,eye,sun)?,"near":self.column(near,eye,sun)?,"far":self.column(far,eye,sun)?});
        if let Some((ground, field)) = trail.mist() {
            reading["mist"] = mist(ground, field, weather, eye, camera.target.map(f64::from));
            if let Some(flux) = trail.ground_radiation() {
                reading["mist"]["radiation"] = json!({
                    "reference_w_m2":flux.clear_loss,
                    "longwave_w_m2":flux.sky_loss,
                    "absorbed_w_m2":flux.absorbed_sun,
                });
            }
        }
        Ok(reading)
    }
}

/// A horizontal scale for viewing the bank, independent of the volume
/// renderer and terrain occlusion. Measure only suspended droplets along
/// the first 50 m of the view ray at half-metre midpoint intervals.
fn mist(
    ground: &thrum_clouds::GroundConfig,
    field: &thrum_cloud_model::Field,
    state: &State,
    eye: [f64; 3],
    target: [f64; 3],
) -> Value {
    let air = state.ground().surface_air(0).expect("lake boundary layer");
    let [amount, peak] = state.ground().envelope(0, true);
    let from = glam::DVec3::from(eye);
    let dir = (glam::DVec3::from(target) - from).normalize_or_zero();
    let mut tau = 0.;
    for i in 0..100 {
        let p = from + dir * (f64::from(i) + 0.5) * 0.5;
        tau += 0.5
            * ground.fog.density(
                &ground.surface,
                field,
                p.to_array(),
                state,
                thrum_cloud_model::Density::Full,
            );
    }
    let count = state.air_wakes().len();
    let mut observation = json!({
        "temperature_c":air.temperature,"vapour_kg_kg":air.vapour,
        "vertical_shear_m":air.shear,"convective_share":air.convective,
        "liquid_g_m3":1000.*air.liquid_water,"sensible_w_m2":air.sensible_flux,
        "cooling":state.ground().cooling(),"amount":amount,"turns":ground.fog.turnover(0,state),
        "peak_m_inv":peak*ground.fog.rows()[0].extinction(),
        "tau_50m":tau,"air_wakes":count,"evicted":state.displaced_air_wakes(),
        "uploaded_wakes":if amount>0. { count } else { 0 }
    });
    if state.ground().mist_patch(0).is_some() {
        // Survey a fixed line across the inlet at Z=0.
        // The spatial solver is coarser than this readout.
        let row = ground.fog.rows()[0];
        let at = |x| state.ground().envelope_at(0, true, [x, 0.]);
        let x_m = [15., 32., 55.];
        let peak = x_m.map(|x| at(x)[1] * row.extinction());
        let liquid = (0..=65)
            .map(|x| {
                let [depth, peak] = at(f64::from(x));
                (depth * peak * row.liquid_water * 1e6).round()
            })
            .collect::<Vec<_>>();
        observation["transect"] = json!({
            "station_x_m":x_m,"peak_m_inv":peak,"z_m":0.0,
            "step_m":1.0,"liquid_mg_m3":liquid,
        });
    }
    observation
}

fn catalogue() -> Result<()> {
    let mut list = Vec::new();
    for (event, walk) in [
        ("tower", 1450),
        ("squall", 1270),
        ("veil", 1050),
        ("winds", 1000),
        ("closing", 20100),
        ("lifting", 3140),
        ("streets", 2870),
        ("ridge", 1260),
        ("clear", 0),
        ("overcast", 0),
        ("crossing", 0),
        ("mist", 0),
        ("hollow", 0),
        ("drift", 0),
    ] {
        let record = event.parse::<Passage>()?;
        let mut add = |variant: &str, selector: String, seconds: u32| -> Result<()> {
            let take = selector.parse::<Passage>()?;
            let weather = take.forcing().parameters;
            if f64::from(take.start()) + f64::from(seconds) * weather.time_scale
                > f64::from(take.duration())
            {
                return Err("comparison runs beyond the weather window".into());
            }
            list.push(json!({"event":event,"view":variant,"passage":selector,"seconds":seconds}));
            Ok(())
        };
        if matches!(event, "crossing" | "mist" | "hollow" | "drift") {
            let takes: &[(&str, &str, u32)] = match event {
                "crossing" => &[
                    ("fixed", "", 16),
                    ("control", ".control", 16),
                    ("seed", ".seed39", 16),
                    ("across", ".across", 9),
                    ("still", ".across.control", 9),
                    ("follow", ".follow", 9),
                    ("follow-control", ".follow.control", 9),
                    ("pair", ".pair", 12),
                    ("pair-control", ".pair.control", 12),
                ],
                "mist" => &[
                    ("fixed", "", 22),
                    ("control", ".control", 22),
                    ("seed", ".seed39", 22),
                    ("walk", ".at300.walk", 20),
                    ("roll", ".at300.rate1", 20),
                ],
                "drift" => &[
                    ("fixed", "", 46),
                    ("control", ".control", 46),
                    ("seed", ".seed39", 46),
                    ("across", ".across", 46),
                    ("still", ".across.control", 46),
                ],
                "hollow" => &[
                    ("dusk", "", 90),
                    ("damp", ".damp.at1200", 43),
                    ("evening", ".damp.broken.at420", 46),
                    ("shadowed", ".broken.across.at47160", 24),
                    ("unshaded", ".broken.across.at47160.control", 24),
                    ("opening", ".broken.across.at47736.rate1", 52),
                    ("across", ".across.at44100", 115),
                    ("night", ".at7200", 100),
                    ("dawn", ".at43200", 150),
                    ("control", ".at43200.control", 150),
                    ("walk", ".at47000.walk", 20),
                ],
                _ => unreachable!(),
            };
            for &(view, options, duration) in takes {
                add(view, format!("{event}{options}"), duration)?;
            }
            continue;
        }
        let full = record.duration() / 60;
        add("fixed", event.to_owned(), full)?;
        let solar = format!("{event}.solar");
        let through_dusk = solar.parse::<Passage>()?.duration() / 60;
        add("solar", solar, through_dusk)?;
        if walk > 0 {
            add("control", format!("{event}.control"), full)?;
            add("seed", format!("{event}.seed39"), full)?;
            add("walk", format!("{event}.at{walk}.walk"), 20)?;
        }
        // The fixed runs expose crossings too short to judge at 60×,
        // as well as a moving sky best checked against a turning camera.
        match event {
            "veil" => add("rough", format!("{event}.rough"), full)?,
            "ridge" => add("layers", format!("{event}.layers"), full)?,
            "lifting" => add("cold-dawn", format!("{event}.solar.control"), full)?,
            "squall" => add("shade", format!("{event}.at758.rate1"), 20)?,
            "closing" => add("shadow", format!("{event}.at19680"), 25)?,
            "streets" => add("night", format!("{event}.solar.at8400.walk"), 20)?,
            _ => {}
        }
    }
    serde_json::to_writer(std::io::stdout().lock(), &list)?;
    Ok(())
}

fn main() -> Result<()> {
    let mut args = std::env::args().skip(1);
    let name = args
        .next()
        .ok_or("expected passage, last tick and sample interval")?;
    if name == "--list" {
        return catalogue();
    }
    let last = args.next().ok_or("missing last tick")?.parse::<u64>()?;
    let stride = args.next().ok_or("missing tick interval")?.parse::<u64>()?;
    if stride == 0 || last > 21600 || args.next().is_some() {
        return Err("invalid survey window".into());
    }
    let take = name.parse::<Passage>()?;
    let (source, mut weather) = take.weather()?;
    let mut trail = take.survey()?;
    let mut field = source.frame(&weather);
    let mut samples = Vec::new();
    for tick in 0..=last {
        if tick > 0 {
            trail.step(&mut weather, tick, STEP)?;
        }
        if tick % stride == 0 || tick == last {
            source.sample_into(&weather, &mut field);
            samples.push(Air::new(&source, &field).read(&weather, &trail)?);
        }
    }
    let record = json!({"passage":name,"step_s":STEP,"forcing":describe(take),
        "order":["liquid","ice","rain"],"parcel_order":["cloud","anvil","rain"],"stride":stride,"samples":samples});
    serde_json::to_writer(std::io::stdout().lock(), &record)?;
    Ok(())
}
