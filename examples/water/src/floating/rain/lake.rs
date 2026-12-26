//! Two independently wet decks over the same fixed-stage lake.
use super::{MovingReceiver, Profile, RainError, ShelterGrid, receiver};
use crate::{SharedMap, clouds::passage::SurfaceRain};
use std::sync::{Arc, Mutex, OnceLock};
use thrum_cloud_model::{Front, State};
use thrum_rain_model::{
    DropHistory, DropSurface, PrecipitationSample, RainField, RainInterval, RainReceivers,
    RainRegion, RainSource, Receiver, ReceiverField, ReceiverMotion, RingProfile,
};
use thrum_water_model::{Bed, Map, RainBands, RainBandsProfile, RateHistory, RingTable};

const WEATHER: RainRegion = RainRegion {
    origin: [-16., -48.],
    spacing: 4.,
    size: [24, 26],
};
const LANE: RainRegion = RainRegion {
    origin: [4., -28.],
    spacing: 2.,
    size: [27, 31],
};
const ENTRY: f64 = 4.;

struct Lake {
    open: ShelterGrid,
    exposure: Vec<f64>,
    bed: Bed,
    highest: f64,
    history: DropHistory,
    boats: [MovingReceiver; 2],
}

impl RainReceivers for Lake {
    fn field(&self) -> ReceiverField<'_> {
        ReceiverField {
            weather: WEATHER,
            region: LANE,
            shelters: &self.open,
            exposures: &self.exposure,
            history: &self.history,
            cursor: self.boats[0].cursor(),
        }
    }
    fn highest_bed(&self) -> f64 {
        self.highest
    }
    fn moving(&self) -> &[MovingReceiver] {
        &self.boats
    }
    fn surface_at(&self, p: [f64; 2], _: f64) -> Option<DropSurface> {
        let y = self.bed.height(p)?;
        Some(DropSurface {
            height: y.max(0.),
            normal: [0., 1., 0.],
            receiver: if y < 0. {
                Receiver::Water(-y)
            } else {
                Receiver::Ground
            },
        })
    }
}

impl Lake {
    fn new(map: &Map, dt: f64) -> Result<Self, RainError> {
        let open = ShelterGrid::prepare(
            LANE.origin,
            LANE.size,
            &[],
            &Profile {
                canopy_cell: LANE.spacing,
                edge_width: 0.,
                ..Profile::default()
            },
        )?;
        let bed = map.bed().clone();
        let count = LANE.count()?;
        let highest = (0..count)
            .filter_map(|i| bed.height(LANE.centre(i)))
            .fold(0., f64::max);
        let boat = receiver(dt)?;
        Ok(Self {
            open,
            bed,
            highest,
            history: DropHistory::new(dt)?,
            exposure: vec![1.; count],
            boats: [boat.clone(), boat],
        })
    }

    fn step(
        &mut self,
        poses: [ReceiverMotion; 2],
        source: RainSource<'_>,
        tick: u64,
        dt: f64,
    ) -> Result<f64, RainError> {
        let field = RainField::sample(WEATHER, source, tick - 1, 1.8)?;
        let peak = field.peak();
        for (boat, motion) in self.boats.iter_mut().zip(poses) {
            let PrecipitationSample::Valid(rain) = source.sample(motion.position, tick - 1) else {
                return Err(RainError::Input("launch outside front"));
            };
            let interval = RainInterval {
                from_tick: tick - 1,
                to_tick: tick,
                source_revision: 1,
                control_epoch: 0,
                product_revisions: [1, 1],
                flux: rain.flux,
                drying: 0.2 / 3600.,
                world_dt: dt,
            };
            boat.apply(interval, motion, rain.velocity)?;
        }
        self.history.commit(field)?;
        Ok(peak)
    }
}

pub(crate) struct DeckRain {
    lake: Arc<Mutex<Lake>>,
    pub(crate) wet: thrum_water::wet_ground::MovingWetness,
}

pub(crate) type Setup = Box<dyn FnOnce(Front, &State) -> SurfaceRain>;

impl DeckRain {
    pub(crate) fn new(map: &mut Map, dt: f64) -> Result<Self, Box<dyn std::error::Error>> {
        static TABLE: OnceLock<Arc<RingTable>> = OnceLock::new();
        let lake = Lake::new(map, dt)?;
        let table = TABLE.get_or_init(|| Arc::new(RingProfile::default().table()));
        let model = RainBands::new(
            RainBandsProfile::default(),
            Arc::clone(table),
            RateHistory::dry(dt, -1, 62),
            Arc::new(lake.open.canopy().clone()),
        )
        .map_err(|e| format!("{e:?}"))?;
        map.set_rain(Some(model));
        Ok(Self {
            wet: thrum_water::wet_ground::MovingWetness::new(&lake.boats, 0.075)
                .ok_or("invalid deck wetness footprint")?,
            lake: Arc::new(Mutex::new(lake)),
        })
    }

    pub(crate) fn field(&self) -> Result<thrum_water::SpatialRain, thrum_water::WaterError> {
        thrum_water::SpatialRain::new(Arc::clone(&self.lake), 0., ENTRY)
    }

    pub(crate) fn setup(
        mut self,
        poses: impl Fn() -> [ReceiverMotion; 2] + Send + 'static,
        map: SharedMap,
    ) -> Setup {
        Box::new(move |source, initial| {
            let mut frame = source.frame(initial);
            Box::new(move |state, tick, dt| {
                source.sample_into(state, &mut frame);
                // The boat step precedes the weather publication. Copy both
                // poses under one lock, before taking the lake's lock.
                let current = poses();
                let mut map = map.lock().expect("launch lake");
                let mut lake = self.lake.lock().expect("moving receivers");
                let flux = lake
                    .step(current, RainSource::Front(Some((&frame, state))), tick, dt)
                    .expect("committed launch interval");
                assert!(self.wet.publish(&lake.boats));
                let mut history = map.rain().expect("launch rain").history().clone();
                history.last = i64::try_from(tick).expect("lake tick") - 2;
                history.tick = dt;
                history.commit(flux);
                map.set_rate_history(history).expect("lake rates");
            })
        })
    }
}
#[cfg(test)]
mod tests {
    use super::super::{PLANK, SEAM};
    use thrum_rain_model::MovingReceiver;

    // Weight by exposed area so subdividing a single bright triangle
    // cannot make a nearly dry deck pass.
    fn exposed(deck: &MovingReceiver, class: usize) -> f64 {
        let mut wet = 0.;
        let mut area = 0.;
        for ((p, store), &kg) in deck
            .patches()
            .iter()
            .zip(deck.stores())
            .zip(deck.received())
        {
            if p.class == class && p.local[0].abs() > 1.4 && kg > 0. {
                let fraction = if class == PLANK {
                    store.fill
                } else {
                    store.surface / deck.classes()[class].relief
                };
                area += p.area;
                wet += p.area * fraction;
            }
        }
        assert!(area > 0.);
        wet / area
    }

    #[test]
    fn both_boats_take_the_same_front_and_keep_independent_water_accounts() {
        use crate::{
            clouds::passage::Passage,
            shore::{self, Site, valley::Surface},
        };
        use std::{sync::Arc, time::Duration};
        let take = "tower.pair.at1450".parse::<Passage>().unwrap();
        let (source, mut state) = take.weather().unwrap();
        let mut scene = shore::weather_shore(Site::Lake, take, Surface::Live, true).unwrap();
        let map = scene.survey.map;
        let boat = scene.launch.as_mut().unwrap();
        let dt = Duration::from_nanos(16_666_667).as_secs_f64();
        boat.step(0, dt, &map.lock().unwrap());
        let rain = scene.rain.take().unwrap();
        let lake = Arc::clone(&rain.lake);
        let mut receive = rain.setup(boat.rain_poses(), Arc::clone(&map))(source, &state);
        let mut total = [0.; 2];
        let mut runoff = [0.; 2];
        let mut sides = [[0.; 2]; 2];
        let mut aft = [[0.; 2]; 2];
        let mut high = 0.0_f64;
        let mut early = [[0.; 2]; 2];
        // Eight seconds: the lead boat has turned, so that both its walls are wet.
        for tick in 1..=480 {
            boat.step(tick, dt, &map.lock().unwrap());
            receive(&mut state, tick, dt);
            state.step(tick, dt).unwrap();
            let lake = lake.lock().unwrap();
            for (i, b) in lake.boats.iter().enumerate() {
                let r = b.receipt();
                assert_eq!(r.tick, tick);
                high = high.max(r.balance_error().abs());
                total[i] += r.incident;
                runoff[i] += r.external_reservoir;
                for (p, &kg) in b.patches().iter().zip(b.received()) {
                    if p.class == super::super::CABIN && p.normal[2].abs() > 0.85 {
                        sides[i][usize::from(p.normal[2] > 0.)] += kg;
                    }
                    if p.class == PLANK && p.local[0].abs() > 1.4 {
                        aft[i][usize::from(p.local[0] > 0.)] += kg;
                    }
                }
                if matches!(tick, 1 | 124 | 358 | 480) {
                    let fill = [exposed(b, PLANK), exposed(b, SEAM)];
                    if tick == 124 {
                        early[i] = fill;
                    }
                    eprintln!("tick {tick} hull {i}, open planks and caulk {fill:.5?}");
                    let front = lake.history.latest().unwrap();
                    let v = b
                        .pose_at(lake.history.end().unwrap())
                        .unwrap()
                        .relative_velocity([0.; 3], b.precipitation_velocity());
                    eprintln!(
                        "tick {tick} hull {i}, top flux {:.6}, velocity {v:.2?}, captured {:.5}, carried {:.5}, runoff {:.5}",
                        front.peak(),
                        total[i],
                        r.after,
                        runoff[i]
                    );
                }
            }
        }
        eprintln!(
            "hulls {total:?}, runoff {runoff:?}, walls {sides:?}, aft/fore {aft:?}, error {high:e}"
        );
        assert!(
            early
                .iter()
                .all(|&[planks, seams]| planks > 0.3 && seams > planks),
            "exposed wood should begin to darken and joints should gloss first in two seconds, got {early:?}"
        );
        assert!(high < 1e-9);
        assert!(total.into_iter().all(|v| v > 0.1));
        assert!(runoff.into_iter().all(|v| v > 0.));
        assert!(aft.iter().flatten().all(|&kg| kg > 0.01));
        // Only the lead boat turns far enough to swap the windward wall.
        assert!(sides[0].iter().all(|&kg| kg > 0.01));
        assert!(sides[1][0] > 0.01 && sides[1][1] == 0.);
    }
}
