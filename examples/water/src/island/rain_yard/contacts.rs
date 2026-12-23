//! Contact history for the uniform yard. The two catchments and wet ground
//! keep their original water accounts, even during a time-lapse fill.
use super::{BODY, CELL, GroundStores, Map, ORIGIN, PAVING, SIZE, TRACK_ROWS, Yard};
use glam::DVec3;
use std::{
    collections::VecDeque,
    error::Error,
    sync::{Arc, Mutex},
    time::Duration,
};
use thrum_rain_model::{
    Drain, DropHistory, DropSurface, Precipitation, RainField, RainPatch, RainReceivers,
    RainRegion, RainSource, ReceiverField, ShelterGrid, StreamCursor, WetPoint, wetness,
};
use thrum_water::SpatialRain;
use thrum_water_model::{BodyKind, NO_HOLLOW};

const REGION: RainRegion = RainRegion {
    origin: ORIGIN,
    spacing: CELL,
    size: SIZE,
};
// A single authored rate over the island. Ground detail is local to the yard.
const WEATHER: RainRegion = RainRegion {
    origin: [-512.0; 2],
    spacing: 1024.0,
    size: [1, 1],
};
const VELOCITY: [f64; 3] = [0.0, -7.0, 0.0];

struct Page {
    levels: Vec<f64>,
    marks: Vec<f64>,
    stores: GroundStores,
}

impl Page {
    fn new(yard: &Yard) -> Self {
        let mut page = Self {
            levels: Vec::with_capacity(yard.levels.len()),
            marks: Vec::with_capacity(yard.levels.len()),
            stores: yard.stores.clone(),
        };
        page.read(yard);
        page
    }

    fn read(&mut self, yard: &Yard) {
        self.levels.clear();
        self.marks.clear();
        self.stores.clone_from(&yard.stores);
        for patch in &yard.patches {
            for (i, &mark) in patch.rain.marks().iter().enumerate() {
                let pit = patch
                    .tree
                    .node(u32::try_from(i).expect("hollow label"))
                    .lower;
                let level = yard.levels[self.levels.len()];
                // An empty hollow publishes its pit height. A sloping tile
                // can dip below that datum without holding any water.
                let active = |height| {
                    if height > pit {
                        height
                    } else {
                        f64::NEG_INFINITY
                    }
                };
                self.levels.push(active(level));
                self.marks.push(active(mark));
            }
        }
    }
}

pub(super) struct Contacts {
    shelters: ShelterGrid,
    patches: Vec<RainPatch>,
    exposures: Vec<f64>,
    history: DropHistory,
    past: VecDeque<Page>,
    current: Page,
}

impl Yard {
    pub(in crate::island) fn contacts(
        &mut self,
        map: &Map,
        dt: Duration,
    ) -> Result<SpatialRain, Box<dyn Error>> {
        let BodyKind::Hollows(grid) = &map.body(BODY).ok_or("missing yard")?.kind else {
            return Err("yard is not a hollows body".into());
        };
        let shelters =
            super::super::storm::bank::shelters(&self.profile, ORIGIN, [0.0; 3], [0.0; 3])?;
        let mut exposures = Vec::with_capacity(grid.cell_count());
        let mut patches = Vec::with_capacity(grid.cell_count());
        for (i, (&bed, &label)) in grid.heights().iter().zip(grid.labels()).enumerate() {
            let [x, z] = REGION.centre(i);
            let slope = |axis: usize| {
                let at = |d: f64| {
                    let mut p = [x, z];
                    p[axis] += d;
                    REGION.index(p).map_or(bed, |j| grid.heights()[j])
                };
                (at(-CELL) - at(CELL)) / (2.0 * CELL)
            };
            let normal = DVec3::new(slope(0), 1.0, slope(1)).normalize().to_array();
            let class = if i < SIZE[0] * TRACK_ROWS { 0 } else { PAVING };
            let drain = if label == NO_HOLLOW {
                Drain::Edge
            } else {
                Drain::Hollow(label)
            };
            patches.push(RainPatch {
                bed,
                normal,
                class,
                drain,
            });
            exposures.push(shelters.exposure([x, bed, z], VELOCITY));
        }
        let history = DropHistory::new(dt.as_secs_f64())?;
        let contacts = Arc::new(Mutex::new(Contacts {
            shelters,
            patches,
            exposures,
            past: VecDeque::with_capacity(history.capacity()),
            history,
            current: Page::new(self),
        }));
        let rain = SpatialRain::new(Arc::clone(&contacts), 12.0, 21.3)?.with_uniform_exterior();
        self.contacts = Some(contacts);
        Ok(rain)
    }
}

impl Contacts {
    pub(super) fn commit(&mut self, flux: f64, yard: &Yard) {
        let source = RainSource::Authored(Precipitation {
            flux,
            velocity: VELOCITY,
        });
        let field = RainField::sample(WEATHER, source, yard.stores.tick() - 1, 18.12)
            .expect("validated yard controls");
        self.history.commit(field).expect("one yard page per tick");
        // Preserve the surface at the start of this interval. Reuse its
        // small table and hollow levels once the last ring has expired.
        let next = if self.past.len() == self.history.capacity() {
            let mut slot = self.past.pop_front().expect("full history");
            slot.read(yard);
            slot
        } else {
            Page::new(yard)
        };
        self.past
            .push_back(std::mem::replace(&mut self.current, next));
    }
}

impl RainReceivers for Contacts {
    fn highest_bed(&self) -> f64 {
        self.patches
            .iter()
            .map(|p| p.bed)
            .fold(f64::NEG_INFINITY, f64::max)
    }

    fn field(&self) -> ReceiverField<'_> {
        ReceiverField {
            weather: WEATHER,
            region: REGION,
            shelters: &self.shelters,
            exposures: &self.exposures,
            history: &self.history,
            cursor: StreamCursor {
                applied_tick: self.current.stores.tick(),
                ..StreamCursor::default()
            },
        }
    }

    fn surface_at(&self, point: [f64; 2], time: f64) -> Option<DropSurface> {
        let i = REGION.index(point)?;
        let page = if time >= self.history.end()? {
            &self.current
        } else {
            self.past.get(self.history.page_index(time)?)?
        };
        let patch = self.patches[i];
        let [x, z] = REGION.centre(i);
        let offset = [point[0] - x, point[1] - z];
        let level = match patch.drain {
            Drain::Hollow(id) => {
                let j = id as usize;
                let hit = patch.contact(offset, page.levels[j], 0.0);
                // Ground below a receding pool's mark has damp pores but no film.
                if hit.height <= page.levels[j] || hit.height < page.marks[j] {
                    return Some(hit);
                }
                page.levels[j]
            }
            _ => f64::NEG_INFINITY,
        };
        let wet = wetness(
            &page.stores,
            patch.class,
            WetPoint {
                exposure: self.exposures[i],
                normal: patch.normal,
                pattern: None,
            },
        );
        Some(patch.contact(offset, level, wet.surface))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::island::{Wind, prepare_island_map, rain_yard::Weather};
    use thrum_rain_model::{ImpactSchedule, Profile, RainImpacts, RainWindow, Receiver};

    #[test]
    fn yard_impacts_follow_the_receiving_tick_through_a_fast_fill() {
        let profile = Profile {
            edge_width: 0.45,
            ..Profile::default()
        };
        let mut yard = Yard::prepare(profile, Some(true)).unwrap();
        let mut map =
            prepare_island_map(&Wind::Trade.forcing(), None, Some((&yard, true))).unwrap();
        let dt = Duration::from_secs_f64(1.0 / 60.0);
        let _field = yard.contacts(&map, dt).unwrap();
        let shared = Arc::clone(yard.contacts.as_ref().unwrap());
        let weather = Weather::new(100., 0., 360.);
        let pit = [147.2, 66.2];
        let step = dt.as_secs_f64();
        yard.step(weather, dt, &mut map).unwrap();
        let original = shared.lock().unwrap().surface_at(pit, 0.).unwrap();
        assert_eq!(original.receiver, Receiver::Ground);
        for _ in 1..60 {
            yard.step(weather, dt, &mut map).unwrap();
        }
        let bands = yard.bands().unwrap();
        let contacts = shared.lock().unwrap();
        let now = 60. * step;
        assert_eq!(contacts.history.end(), Some(now));
        assert_eq!(contacts.surface_at(pit, 0.), Some(original));
        let wet = contacts.surface_at(pit, now).unwrap();
        assert!(
            matches!(wet.receiver, Receiver::Water(depth) if depth > 0.005),
            "{wet:?}"
        );
        assert_eq!(wet.height, map.sample(pit).unwrap().row.level);
        let mut schedule = ImpactSchedule::default();
        let evaluate = |centre| RainWindow {
            centre,
            bottom: 12.,
            top: 21.3,
        };
        let hits = schedule.evaluate(
            &*contacts,
            &bands,
            RainImpacts::High,
            evaluate(pit),
            now,
            step,
        );
        let mut water = 0;
        let mut ground = 0;
        for hit in hits {
            let impact = hit.impact;
            let [x, y, z] = impact.point;
            if let Some(surface) = contacts.surface_at([x, z], impact.time)
                && !matches!(impact.receiver, Receiver::Shelter(_))
            {
                assert!((y - surface.height).abs() < 1e-5);
                assert_eq!(impact.receiver, surface.receiver);
                water += usize::from(hit.phases.ring.is_some());
                ground += usize::from(hit.phases.splash.is_some());
            }
        }
        assert!(water > 0 && ground > 0, "rings {water}, splashes {ground}");
        let roof = schedule.evaluate(
            &*contacts,
            &bands,
            RainImpacts::High,
            evaluate([152.3, 68.0]),
            now,
            step,
        );
        let mut intercepted = 0;
        for hit in roof {
            let [x, y, z] = hit.impact.point;
            if (151.6..153.1).contains(&x) && (67.75..68.3).contains(&z) {
                assert!(matches!(hit.impact.receiver, Receiver::Shelter(_)));
                assert!(y > 20.3);
                intercepted += 1;
            }
        }
        assert!(intercepted > 0);
        drop(contacts);
        let dry = Weather::new(0., 100., 240.);
        for _ in 0..130 {
            yard.step(dry, dt, &mut map).unwrap();
        }
        let contacts = shared.lock().unwrap();
        assert!(contacts.surface_at(pit, 0.).is_none());
        assert_eq!(contacts.history.latest().unwrap().peak(), 0.);
        assert_eq!(
            schedule.evaluate(
                &*contacts,
                &bands,
                RainImpacts::High,
                evaluate(pit),
                190. * step,
                step
            ),
            &[]
        );
    }
}
