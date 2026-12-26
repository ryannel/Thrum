//! A walk from an open-sided shelter to the lake through a passing shower.
//! One convective front supplies both the sky and the liquid on the ground.
pub(super) mod bank;
mod walk;

use super::{
    Arc, Bed, Body, BodyKind, ContentStatus, Controls, Duration, Error, Look, Map, MeshPlacement,
    Mutex, SkyGame, Water, Wind, rain_yard,
};
use crate::{SharedMap, SharedReport, clouds::passage, quality};
use thrum_cloud_model::{ColdPool, Front, Parameters, Sounding, State};
use thrum_rain_model::{RainField, RainInterval, RainRegion, RainSource, RainTiles};
use thrum_water::{SpatialRain, wet_ground::WetGround};

// The clearing wind blows off the bank. At the end of the walk there
// are only 2.5 m of water upwind of the patch the player is looking at.
const CLEARING_WIND: [f64; 2] = [0.6, -0.68];

fn lake_forcing() -> thrum_sea_model::Forcing {
    let mut forcing = Wind::Breeze.forcing();
    let [x, z] = CLEARING_WIND;
    forcing.wind_speed = x.hypot(z);
    forcing.wind_direction = z.atan2(x);
    forcing.fetch = 2.5;
    forcing
}

/// Submitted rain sources retained for inspection and paired cost captures.
pub struct Storm {
    /// Playable, cooked island scene.
    pub game: SkyGame,
    /// Submitted water and rain work.
    pub report: SharedReport,
    /// Weather publication for the same tick.
    pub weather: thrum_clouds::WeatherInput,
    /// Live map with the lake, puddles and physical rain queries.
    pub map: SharedMap,
    /// Committed film, shelter and water receipts.
    pub tiles: Arc<Mutex<RainTiles>>,
}

fn weather() -> Result<(Front, State), Box<dyn Error>> {
    let air = Sounding {
        temperature: 25.0,
        dew_point: 19.0,
        lapse_rate: 7.6,
        cap: 10200.0,
        shear: [-17.2, -7.3],
    };
    // Place the bank on the trailing side of the convective cell. Only
    // weather time advances at 10x. Flight and impact ages use world time.
    let pool = ColdPool {
        origin: [16800.0 - 10470.0 + 167.0, 0.0, -12600.0 + 9010.0 + 38.0],
        direction: [-0.8, 0.6],
        depth: 1200.0,
        deficit: 7.0,
    };
    let source = Front::isolated(33, air, pool)?.with_local_trigger(0.0)?;
    let parameters = Parameters {
        coverage: 0.9,
        kind: 1.0,
        wind: [8.8, -6.6],
        time_scale: 10.0,
        tower: None,
    };
    let state = State::new(parameters, 2.0, 0)?.with_steady_history(1250.0)?;
    Ok((source, state))
}

const WEATHER: RainRegion = RainRegion {
    origin: [128.0, -44.0],
    spacing: 6.0,
    size: [24, 19],
};

fn receive(
    source: Front,
    initial: &State,
    map: SharedMap,
    tiles: Arc<Mutex<RainTiles>>,
    mut wet: WetGround,
) -> passage::SurfaceRain {
    let mut frame = source.frame(initial);
    Box::new(move |state, tick, dt| {
        let mut target = state.parameters();
        target.wind = match tick {
            0..360 | 600..750 => [0.75, 0.28],
            360..600 => [-1.8, 4.0],
            750..1260 => [-3.4, 5.6],
            _ => CLEARING_WIND,
        };
        state.set_target(target).expect("wind over the lake");
        source.sample_into(state, &mut frame);
        let field = RainField::sample(
            WEATHER,
            RainSource::Front(Some((&frame, state))),
            tick - 1,
            13.8,
        )
        .expect("bank inside weather");
        let flux = field.peak();
        let interval = RainInterval {
            from_tick: tick - 1,
            to_tick: tick,
            source_revision: 33,
            control_epoch: 0,
            product_revisions: [1, 1],
            flux,
            drying: 0.2 / 3600.0,
            world_dt: dt,
        };
        let mut map = map.lock().expect("water map");
        let mut tiles = tiles.lock().expect("lake rain");
        tiles.apply(interval, field).expect("rain exchange");
        assert!(wet.publish_spatial(&tiles));
        map.set_levels(3, tiles.levels()).expect("puddle levels");
        let mut history = map.rain().expect("rain bands").history().clone();
        history.last = i64::try_from(tick).expect("lake tick") - 2;
        history.tick = dt;
        history.commit(flux);
        map.set_rate_history(history).expect("rain history");
    })
}

/// Take the bank route through the shower. The dry comparison leaves the
/// weather and the player's clock running while omitting the water pass.
/// # Errors
/// Invalid world products, cooked geometry, weather or water settings.
pub fn build_slanted_shelter(draw_water: bool) -> Result<Storm, Box<dyn Error>> {
    let dt = Duration::from_secs_f64(1.0 / 60.0);
    let (map, tiles, wet) = bank::prepare(dt.as_secs_f64())?;
    let map = Arc::new(Mutex::new(map));
    let tiles = Arc::new(Mutex::new(tiles));
    let (source, state) = weather()?;
    let field = SpatialRain::new(Arc::clone(&tiles), 12.0, 18.0)?;
    let spectrum = thrum_water_model::wind_chop(&lake_forcing())?;
    let mut profile = crate::profile(&spectrum);
    profile.optics = Some(thrum_water::Optics {
        reflection_reach: 96.0,
        ..thrum_water::Optics::default()
    });
    profile.scene_mirror = true;
    profile.rain_streaks = true;
    let water = Water::mapped(Arc::clone(&map), spectrum, profile)?
        .with_quality(quality::launch())
        .with_spatial_rain(field)?;
    let report = water.report();
    let mut meshes = super::placements(&map, true, 0.0);
    meshes.extend(bank::placements());
    let game = SkyGame::new(Controls::new(), walk::camera(0, 0.0), |_, sky| {
        // The glancing reflection crosses the near rut as the player
        // crouches, revealing ring motion even against plain soil.
        sky.sun_elevation_degrees = 17.0;
        sky.sun_azimuth_degrees = 291.0;
        sky.temporal_inputs = true;
    })
    .with_look(Look::reference())
    .with_endpoint_camera(|endpoint, alpha| walk::camera(endpoint.tick, alpha))
    .with_ground(None)
    .with_temporal_sampling(cfg!(target_arch = "wasm32"))
    .with_tick_duration(dt)?
    .with_wetness(wet.provider())
    .with_meshes_and_material(meshes, Some(("water island", &super::island_material(0.0))))?;
    let game = quality::light_scene(game, quality::launch())?;
    let exchange = receive(
        source.clone(),
        &state,
        Arc::clone(&map),
        Arc::clone(&tiles),
        wet,
    );
    let (game, weather) =
        passage::install_front(game, source, state, passage::FrontRain::Surface(exchange))?;
    let game = if draw_water {
        game.with_contribution(Box::new(water), || ContentStatus::Drawn(1))
    } else {
        game
    };
    Ok(Storm {
        game,
        report,
        weather,
        map,
        tiles,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use thrum_rain_model::Receiver;

    #[test]
    fn bank_route_reaches_the_water_and_opens_to_the_gust() {
        let (_, tiles, _) = bank::prepare(1.0 / 60.0).expect("surveyed bank");
        let surface_class = |point| {
            let region = tiles.terrain().region;
            tiles.terrain().ground[region.index(point).expect("bank")].class
        };
        assert_eq!(surface_class([164.0, 40.0]), 2, "paving");
        assert_eq!(surface_class([164.0, 41.9]), 1, "grass above the paving");
        let under = [168.1, 39.88];
        let puddle = tiles.surface(under).expect("puddle");
        let shelter = &tiles.terrain().shelters;
        let here = [under[0], puddle.height, under[1]];
        let lake = tiles.surface([171.0, 28.5]).expect("lake");
        assert!(matches!(puddle.receiver, Receiver::Water(d) if d > 0.01));
        assert!(shelter.exposure(here, [0.0, -7.0, 0.0]) < 0.01);
        assert!(shelter.exposure(here, [-4.0, -7.0, 5.3]) > 0.99);
        assert!(matches!(lake.receiver, Receiver::Water(d) if d > 0.01));
        assert_eq!(lake.height, 12.0);
        // Bracket the first dry bank along the upwind ray from the
        // reflection patch. A long open-water fetch hides the impacts.
        let forcing = lake_forcing();
        let [dx, dz] = CLEARING_WIND.map(|v| v / forcing.wind_speed);
        for (reach, water) in [
            (0.0, true),
            (forcing.fetch - 0.3, true),
            (forcing.fetch + 0.3, false),
        ] {
            let point = [169.6 - reach * dx, 27.15 - reach * dz];
            let surface = tiles.surface(point).expect("upwind shore");
            assert_eq!(
                matches!(surface.receiver, Receiver::Water(_)),
                water,
                "{point:?}"
            );
        }
        // The player can inspect drops on the roof before passing below
        // it. The eye slows as the legs take the landing.
        let eye = |tick| f64::from(walk::camera(tick, 1.0).position[1]);
        assert!(eye(1093) > 15.96);
        for tick in 1060..1130 {
            let acceleration = (eye(tick + 1) - 2.0 * eye(tick) + eye(tick - 1)) * 3600.0;
            assert!(acceleration.abs() < 4.0 * 9.81, "jump at {tick}");
        }
        for tick in 0..=1920 {
            let [x, y, z] = walk::camera(tick, 1.0).position.map(f64::from);
            let surface = tiles
                .surface([x, z])
                .expect("route inside the coupled area");
            assert!(y > surface.height + 0.38, "eye underfoot at {tick}");
            let mut hits = Vec::new();
            shelter.crossings([x, y + 0.12, z], [x, surface.height, z], &mut hits);
            assert!(hits.is_empty(), "player intersected a solid at {tick}");
        }
    }
}
