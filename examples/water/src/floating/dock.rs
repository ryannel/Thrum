//! A dockside cistern and a flat-bottomed workboat on the same sea.
use crate::island::Wind;
use std::{
    error::Error,
    sync::{Arc, Mutex},
    time::Duration,
};
use thrum_app::sky::{Camera, ContentStatus, Controls, Look, SkyGame};
use thrum_water::query::{BodyQuery, QueryLimits, QueryPoint};
use thrum_water_model::{Compartment, GRAVITY, Impulse, Opening, WATER_DENSITY};

pub(super) mod barrel;
mod berth;
pub(super) mod contact;
mod controls;
pub(super) mod ends;
mod froth;
mod hydrostatics;
mod loads;
pub(super) mod tap;
use contact::{Columns, ProbeLine};
use loads::Reaction;
use thrum_water_model::RectangularSlosh;

// 64 intervals in each of three jets, 32 faces and three eight-face
// droplets per interval, plus three impact crowns, 8 spilling rails
// and 48 by 24 quads in the hold. The smaller barrel uses two jets.
const TRIANGLES: u32 = 3 * (64 * (32 + 24) + 32 + 160 + 110 * 8) + 8 * 20 * 9 * 2 + 48 * 24 * 2;
const EMPTY_KG: f64 = 1600.0 + ends::TANKS_KG;
const WATERPLANE: f64 = 3.2 * 1.6;
pub(super) const SIDE: f64 = 0.82;
pub(super) const FLOOR: f64 = 0.09;
pub(super) const BASE: f64 = 0.55;
pub(super) const BARREL_RADIUS: f64 = 0.33;
pub(super) const HOLE_X: [f64; 3] = [-0.7125, 0.7125, -0.2375];
pub(super) const TAP: [f64; 3] = [-0.15, 1.74, 0.0];
pub(super) const TAP_RADIUS: f64 = 0.0675;
const FILL_RATE: f64 = 0.11;
pub(super) const TAP_SPEED: f64 = FILL_RATE / (std::f64::consts::PI * TAP_RADIUS * TAP_RADIUS);
const CAPACITY_HEIGHT: f64 = 0.88;
pub(super) const OUTLET_AREA: f64 = 0.012;
pub(super) const PORT_WIDTH: f64 = 0.36;
pub(super) const PORT_HEIGHT: f64 = 0.16;
// Midpoint stations and open lengths on the four sides of the rail.
pub(super) const RAIL: [[f64; 3]; 8] = [
    [-1.0, -0.81, 1.0],
    [0.0, -0.81, 1.0],
    [1.0, -0.81, 1.0],
    [-1.0, 0.81, 1.0],
    [0.0, 0.81, 1.0],
    [1.0, 0.81, 1.0],
    [-1.61, 0.0, 1.4],
    [1.61, 0.0, 1.4],
];
pub(super) const SILL: [f64; 3] = [0.065, 0.09, 0.07];

#[derive(Clone, Copy)]
pub(super) struct Snapshot {
    pub(super) bottom: f64,
    pub(super) angles: [f64; 2],
    pub(super) depth: f64,
    pub(super) speeds: [f64; 3],
    pub(super) areas: [f64; 3],
    // Advected distance at the throat in local hydraulic radii.
    pub(super) travel: [f64; 3],
    pub(super) breached: u8,
    pub(super) supply_m3_s: f64,
    pub(super) time: f64,
    pub(super) sill: f64,
    pub(super) sea: f64,
    pub(super) outflow_kg: f64,
    pub(super) landed: Option<f64>,
    pub(super) over: [f64; 8],
}

impl Snapshot {
    pub(super) fn open(self, i: usize) -> bool {
        i < HOLE_X.len() && self.breached & (1 << i) != 0
    }

    pub(super) fn submerged(self) -> bool {
        self.depth >= SIDE - FLOOR - 1e-8 && self.sea >= self.bottom + SIDE
    }
}

pub(super) struct Dock {
    pub(super) boat: bool,
    pub(super) previous: Snapshot,
    pub(super) current: Snapshot,
    pub(super) history: std::collections::VecDeque<Snapshot>,
    liquid: Compartment,
    net_litres: f64,
    pub(super) slosh: Option<RectangularSlosh>,
    pub(super) barrel: Option<Box<barrel::Barrel>>,
    pub(super) froth: Option<Box<froth::Froth>>,
    velocity: f64,
    angular_velocity: [f64; 2],
    receiver: ProbeLine,
    ground: Option<berth::Ground>,
}

impl Dock {
    fn new(boat: bool) -> Self {
        let liquid = if boat {
            Compartment::new(3.0 * 1.4, SIDE - FLOOR, 0.0)
        } else {
            Compartment::new(
                std::f64::consts::PI * BARREL_RADIUS.powi(2),
                CAPACITY_HEIGHT,
                0.0,
            )
        }
        .expect("valid dock geometry");
        let initial = Snapshot {
            angles: [0.0; 2],
            bottom: if boat {
                -EMPTY_KG / (WATER_DENSITY * WATERPLANE)
            } else {
                BASE
            },
            depth: 0.0,
            speeds: [0.0; 3],
            areas: [0.0; 3],
            travel: [0.; 3],
            breached: 0,
            supply_m3_s: 0.0,
            time: 0.0,
            sill: 0.32,
            sea: 0.0,
            outflow_kg: 0.0,
            landed: None,
            over: [0.0; 8],
        };
        Self {
            boat,
            previous: initial,
            current: initial,
            history: std::collections::VecDeque::with_capacity(64),
            liquid,
            net_litres: 0.,
            barrel: (!boat).then(|| Box::new(barrel::Barrel::new())),
            froth: boat.then(Box::default),
            slosh: boat.then(|| RectangularSlosh::new([3.0, 1.4]).expect("hold geometry")),
            velocity: 0.0,
            angular_velocity: [0.0; 2],
            receiver: ProbeLine::default(),
            ground: None,
        }
    }

    pub(super) fn display(&self, alpha: f32) -> Snapshot {
        let t = f64::from(alpha);
        let blend = |a: f64, b: f64| a + t * (b - a);
        let (old, new) = (self.previous, self.current);
        Snapshot {
            bottom: blend(old.bottom, new.bottom),
            angles: std::array::from_fn(|i| blend(old.angles[i], new.angles[i])),
            depth: blend(old.depth, new.depth),
            travel: std::array::from_fn(|i| blend(old.travel[i], new.travel[i])),
            time: blend(old.time, new.time),
            sea: blend(old.sea, new.sea),
            over: std::array::from_fn(|i| blend(old.over[i], new.over[i])),
            ..new
        }
    }
    fn step(
        &mut self,
        dt: f64,
        heads: &[f64; contact::N],
        fill: bool,
        mask: u8,
        sill: f64,
    ) -> Reaction {
        self.previous = self.current;
        let s = &mut self.current;
        s.time += dt;
        if s.breached == 0 {
            s.sill = sill;
        }
        let level = if self.boat {
            heads[..4].iter().sum::<f64>() * 0.25
        } else {
            heads[0]
        };
        s.sea = level;
        s.breached |= mask & if self.boat { 0b111 } else { 1 };
        let ports: [Opening; 11] = std::array::from_fn(|i| {
            if !self.boat {
                return Opening {
                    sill_m: s.sill,
                    outside_m: 0.0,
                    effective_area_m2: if s.open(i) { OUTLET_AREA } else { 0.0 },
                };
            }
            if i < 3 {
                let sill = SILL[i];
                // Express the instantaneous heads in the inventory's frame.
                // Until an opening is wetted, the pressure is atmospheric.
                let port = [HOLE_X[i], -0.7];
                let inside = self
                    .slosh
                    .as_ref()
                    .and_then(|v| v.elevation_m(port))
                    .unwrap_or(0.0)
                    .clamp(sill - (SIDE - FLOOR), sill);
                let outside = heads[4 + i] - s.floor_height(port) - inside;
                return self
                    .liquid
                    .slot(
                        sill - inside,
                        PORT_HEIGHT,
                        if s.open(i) { PORT_WIDTH } else { 0.0 },
                        outside,
                    )
                    .expect("port");
            }
            // The open rail extends to the outside surface.
            let [x, z, _] = RAIL[i - 3];
            let outside = heads[7 + i - 3] - s.floor_height([x, z]);
            let sill = SIDE - FLOOR;
            self.liquid
                .slot(sill, (outside - sill).max(0.0), RAIL[i - 3][2], outside)
                .expect("rail")
        });
        let mut receipt = self
            .liquid
            .advance(dt, 0.0, ports)
            .expect("bounded dock flows");
        if let Some(barrel) = self.barrel.as_mut() {
            let (rate, arrived) = barrel.advance(
                &mut self.liquid,
                self.previous.time,
                dt,
                fill,
                &receipt,
                s.sill,
            );
            s.supply_m3_s = rate;
            receipt.supplied_m3 = arrived;
        }
        self.net_litres =
            (receipt.supplied_m3 + receipt.transferred_m3.into_iter().sum::<f64>()) * 1000.;
        s.speeds = std::array::from_fn(|i| receipt.speeds_mps[i]);
        s.areas = std::array::from_fn(|i| {
            if s.speeds[i].abs() > 1e-8 {
                (receipt.transferred_m3[i] / (dt * s.speeds[i])).max(0.0)
            } else {
                0.0
            }
        });
        for i in 0..3 {
            if s.areas[i] > 1e-8 {
                s.travel[i] += dt * s.speeds[i].abs() / tap::Inlet::radius(s.areas[i], self.boat);
            }
        }
        s.over = std::array::from_fn(|i| receipt.transferred_m3[i + 3] / dt);
        s.depth = self.liquid.depth_m();
        if let Some(ref mut waves) = self.slosh {
            let pulses = s.transfers(&receipt);
            waves
                .advance_inclined(dt, &self.liquid, &pulses, s.angles)
                .expect("accepted transfers");
            if let Some(ref mut foam) = self.froth {
                foam.advance(dt, *s, waves, &pulses);
            }
        }
        s.outflow_kg = -receipt.transferred_m3[0] * WATER_DENSITY;
        if self.history.len() == 64 {
            self.history.pop_back();
        }
        let reaction = if self.boat {
            s.balance(
                dt,
                heads,
                self.liquid.mass_kg(),
                self.slosh.as_ref().expect("hold").first_moment_m4(),
                (&mut self.velocity, &mut self.angular_velocity),
                self.ground,
            )
        } else {
            Reaction::default()
        };
        self.history.push_front(*s);
        reaction
    }
}

/// Construct the dock inspection with the barrel or workboat in focus.
/// # Errors
/// Returns any rejected forcing, water profile or control.
/// # Panics
/// If the scene locks are poisoned.
#[expect(
    clippy::cast_possible_truncation,
    reason = "bounded foam power in presentation precision"
)]
pub fn build(boat: bool) -> Result<(SkyGame, crate::SharedReport), Box<dyn Error>> {
    let wind = Wind::Breeze;
    let spectrum = thrum_sea_model::Spectrum::build(&wind.forcing())?;
    let sea = super::scene::sea_over(wind, berth::cove().map_err(|e| format!("berth: {e:?}"))?)?;
    let ground = boat.then(|| berth::Ground::new(sea.bed()));
    let line = crate::shore::BankFilm::horizontal(sea.body(0).expect("sea").level);
    let (shore, _) = super::Landscape::new(
        crate::shore::Site::Sea,
        sea.bed().clone(),
        Arc::new(Mutex::new(line)),
    );
    let map = Arc::new(Mutex::new(sea));
    let mut profile = crate::profile(&spectrum);
    profile.optics = Some(thrum_water::Optics::default());
    profile.caustics = true;
    profile.scene_mirror = true;
    profile.query = Some(QueryLimits {
        points: contact::count(boat),
        max_age: 3,
    });
    profile.interaction = Some(thrum_water::interaction::Limits::default());
    let field = super::fallback(&spectrum, profile.waves.choppiness)?;
    let mut water = thrum_water::Water::mapped(Arc::clone(&map), spectrum, profile)?
        .with_quality(crate::quality::launch())
        .with_caustic_projection(crate::quality::projection());
    let mailbox = water.query_mailbox().expect("dock columns");
    let mut generation = 0u32;
    let waves = water.interaction_mailbox().expect("interaction waves");
    let foam = water.enable_foam(wind.velocity())?;
    let report = water.report();
    let state = Arc::new(Mutex::new(Dock {
        ground,
        ..Dock::new(boat)
    }));
    let draw = super::draw::DockDraw::new(Arc::clone(&state), water.optics_bodies());
    let inspection = Arc::clone(&state);
    let skin = Arc::clone(&state);
    let liquid = thrum_water::liquid::Liquid::new(TRIANGLES, move |frame, elapsed, vertices| {
        let dock = skin.lock().expect("dock endpoints");
        super::draw::liquid_mesh(vertices, &dock, frame.time.alpha, elapsed);
    })
    .with_scene_paths(
        crate::quality::launch().level(thrum_water::quality::Setting::SeeThroughWater) >= 2,
    );
    let mut panel = Controls::new();
    let read = controls::actions(&mut panel, boat)?;
    let mut show = controls::gauges(&mut panel, boat)?;
    let gauges = Arc::clone(&state);
    let sun = panel
        .slider("sun.elevation", "Sun elevation", -12.0..=88.0)
        .default(if boat { 39.0 } else { 19.0 })
        .add()?;
    let azimuth = panel
        .slider("sun.azimuth", "Sun azimuth", 0.0..=360.0)
        .default(if boat { 159.0 } else { 132.0 })
        .add()?;
    let solar = crate::settings::solar_time(&mut panel)?;
    let commands = Arc::new(Mutex::new(read(&panel)));
    let input = Arc::clone(&commands);
    let heading = Arc::clone(&commands);
    let initial = camera(boat, *commands.lock().expect("initial controls"), 0.0);
    let game = SkyGame::new(panel, initial, move |values, sky| {
        *input.lock().expect("dock controls") = read(values);
        sky.sun_elevation_degrees = values.get(sun);
        sky.sun_azimuth_degrees = values.get(azimuth);
        solar(values, sky);
        sky.temporal_inputs = true;
        sky.exposure_compensation_ev = 1.25;
    })
    .with_look(Look::reference())
    .with_presentation_camera(move |alpha| {
        let cmd = *heading.lock().expect("camera controls");
        let s = inspection.lock().expect("dock").display(alpha);
        camera(boat, cmd, s.time as f32)
    })
    .with_status_readouts(move |panel| {
        show(panel, &gauges.lock().expect("dock inventory"));
    })
    .with_ground(None)
    .with_temporal_sampling(true)
    .with_tick_duration(Duration::from_nanos(16_666_667))?
    .with_fixed_update_endpoint(move |endpoint, step| {
        let tick = endpoint.tick;
        let mut dock = state.lock().expect("dock state");
        let cmd = *commands.lock().expect("dock controls");
        let columns = Columns::new(boat);
        if tick == 0 || cmd.reset {
            *dock = Dock::new(boat);
            dock.ground = ground;
            generation = generation.wrapping_add(1);
            if boat {
                let sea = map.lock().expect("sea");
                let levels = columns.read(None, |p| {
                    sea.surface(&field, p, 0.0)
                        .expect("open water")
                        .sample
                        .height
                });
                drop(sea);
                let initial = levels[..4].iter().sum::<f64>() * 0.25;
                dock.current.bottom += initial;
                dock.current.sea = initial;
                dock.previous = dock.current;
                waves.post_loads(
                    tick,
                    Some(1),
                    Vec::new(),
                    &Reaction::rest().pressures(dock.current),
                );
            } else {
                waves.post_bodies(tick, None, Vec::new());
            }
            mailbox.post(endpoint, vec![columns.request(tick, generation)]);
            return;
        }
        let time = dock.current.time;
        let dt = step.as_secs_f64();
        let answers = mailbox.drain(endpoint, step);
        let answer = answers
            .iter()
            .find(|r| r.id == 1 && r.generation == generation);
        let sea = map.lock().expect("sea");
        let heads = columns.read(answer, |point| {
            mailbox.report_unavailable();
            sea.surface(&field, point, time + dt)
                .expect("open water")
                .sample
                .height
        });
        drop(sea);
        mailbox.post(endpoint, vec![columns.request(tick, generation)]);
        let (fill, mask) = cmd.forcing(boat, time);
        let reaction = dock.step(dt, &heads, fill, mask, cmd.sill);
        let s = dock.current;
        if boat {
            let afloat = s.bottom + SIDE > s.sea && s.bottom < s.sea;
            // The full reaction remains present when the rail goes
            // under. Its pressure at the free surface spreads with depth.
            waves.post_loads(tick, Some(1), Vec::new(), &reaction.pressures(s));
            foam.post(
                tick,
                afloat.then_some(thrum_water::foam::Hull {
                    place: [0.0; 2],
                    forward: [1.0, 0.0],
                    extent: [1.6, 0.8],
                    velocity: [0.0; 2],
                    // This hull heaves in place. Its vertical reaction excites
                    // the wave field, but does no horizontal work at the stern.
                    drag_power: 0.0,
                }),
            );
        } else {
            dock.receive(tick, dt, ProbeLine(heads), |impulse| {
                waves.post_impulse(impulse);
            });
        }
    })
    .with_sun_path(water.sun_path_provider())
    .with_contribution(Box::new(shore), || ContentStatus::Drawn(1))
    .with_contribution(Box::new(draw), || ContentStatus::Drawn(1))
    .with_contribution(Box::new(water), || ContentStatus::Drawn(1))
    .with_contribution(Box::new(liquid), || ContentStatus::Drawn(1));
    Ok((game, report))
}

fn camera(boat: bool, cmd: controls::Command, time: f32) -> Camera {
    let controls::Command {
        demo,
        angle,
        inspect,
        ..
    } = cmd;
    let ramp = |start: f32, end: f32| {
        let t = ((time - start) / (end - start)).clamp(0.0, 1.0);
        t * t * (3.0 - 2.0 * t)
    };
    let (a, r, y, target, z, fov) = if boat {
        let back = if demo { ramp(2.4, 8.0) } else { 1.0 - inspect };
        (
            0.34 + 0.35 * back,
            1.51 + 3.04 * back,
            0.98 + 2.20 * back,
            -0.086 - 0.109 * back,
            -0.32 * (1.0 - back),
            35.0 + 8.0 * back,
        )
    } else {
        let out = if demo {
            ramp(1.7, 3.8) * (1.0 - ramp(12.55, 15.1))
        } else {
            1.0 - inspect
        };
        (
            if demo { 0.94 + 0.25 * out } else { 0.47 },
            0.91 + 2.05 * out,
            3.18 - 1.37 * out,
            1.14 - 0.35 * out,
            0.65 * out,
            39.0,
        )
    };
    let x = if boat && demo {
        -0.62 * (1.0 - ramp(1.8, 3.55))
    } else {
        0.0
    };
    Camera::look_at(
        [x + r * (angle + a).sin(), y, r * (angle + a).cos() + z],
        [x, target, z],
        fov,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn loaded_hull_exceeds_displacement_only_after_flooding() {
        let mut dock = Dock::new(true);
        let keel = dock.current.bottom;
        for _ in 0..600 {
            dock.step(1.0 / 60.0, &[0.0; contact::N], false, 0, 0.32);
        }
        assert!((dock.current.bottom - keel).abs() < 1e-10);
        assert!(dock.liquid.volume_m3().abs() < 1e-10);
        for _ in 0..180 {
            dock.step(1.0 / 60.0, &[0.0; contact::N], false, 1, 0.32);
        }
        assert!(dock.current.bottom < keel && dock.current.bottom > -SIDE);
        assert!(dock.current.depth > 0.0);
        for _ in 0..900 {
            dock.step(1.0 / 60.0, &[0.0; contact::N], false, 0b111, 0.32);
        }
        assert!(dock.liquid.mass_kg() + EMPTY_KG > WATER_DENSITY * WATERPLANE * SIDE);
        assert!(dock.current.bottom < -SIDE && dock.velocity < 0.0);
    }
    #[test]
    fn puncture_keeps_a_flying_tail_until_the_last_transfer_lands() {
        for sill in [0.12, 0.32, 0.71] {
            let mut dock = Dock::new(false);
            let advance = |dock: &mut Dock, fill, hits, height| {
                dock.step(1.0 / 60.0, &[0.0; contact::N], fill, hits, height);
                dock.receive(0, 1.0 / 60.0, ProbeLine::default(), |_| {});
            };
            for _ in 0..180 {
                advance(&mut dock, true, 0, sill);
            }
            let mut vertices = Vec::new();
            for _ in 0..60 {
                advance(&mut dock, false, 1, sill);
            }
            super::super::draw::liquid_mesh(&mut vertices, &dock, 1.0, 1.0 / 60.0);
            assert!(
                vertices
                    .iter()
                    .any(|v| v.position[2] > 0.75 && v.position[1] < 0.16)
            );
            assert!(
                vertices
                    .iter()
                    .all(|v| v.position.iter().all(|x| x.is_finite()))
            );
            for _ in 0..1200 {
                // Moving the aiming control cannot move a hole that already exists.
                advance(&mut dock, false, 1, 0.76);
                if dock.current.outflow_kg == 0.0 {
                    break;
                }
            }
            assert!((dock.current.depth - sill).abs() < 1e-10);
            vertices.clear();
            super::super::draw::liquid_mesh(&mut vertices, &dock, 1.0, 1.0 / 60.0);
            assert!(
                vertices.iter().any(|v| v.curved > 0.0),
                "tail still airborne"
            );
            for _ in 0..90 {
                advance(&mut dock, false, 1, 0.40);
            }
            vertices.clear();
            super::super::draw::liquid_mesh(&mut vertices, &dock, 1.0, 1.0 / 60.0);
            assert!(vertices.iter().all(|v| v.curved == 0.0));
        }
    }

    #[test]
    fn deck_mesh_and_jets_respect_the_declared_triangle_budget() {
        let dt = 1.0 / 60.0;
        for boat in [true, false] {
            let mut d = Dock::new(boat);
            let mut vertices = Vec::with_capacity(TRIANGLES as usize * 3);
            let capacity = vertices.capacity();
            for i in 0..980 {
                let hits = if i < 80 {
                    0
                } else if boat {
                    0b111
                } else {
                    1
                };
                let mut heads = [0.0; contact::N];
                if boat && i > 140 {
                    heads[7..15].fill(0.40);
                }
                d.step(dt, &heads, !boat && i < 255, hits, 0.34);
                if !boat {
                    d.receive(i, dt, ProbeLine::default(), |_| {});
                }
                if i % 7 != 0 {
                    continue;
                }
                vertices.clear();
                super::super::draw::liquid_mesh(&mut vertices, &d, 0.625, 1.0 / 60.0);
                assert!(vertices.len().is_multiple_of(3));
                assert_eq!(vertices.capacity(), capacity);
                for v in &vertices {
                    assert!(
                        v.position
                            .into_iter()
                            .chain(v.normal)
                            .chain(v.displacement)
                            .chain([v.thickness, v.aeration, v.curved])
                            .all(f32::is_finite)
                    );
                }
            }
        }
    }
}
