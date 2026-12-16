//! Coupling at the aperture, the hull and the sea. Use the same delayed
//! queries, dry-column policy and analytic fallback as the other floats.
use super::{BASE, BodyQuery, Dock, GRAVITY, HOLE_X, Impulse, QueryPoint, SIDE, Snapshot};
use thrum_water::query::BodyAnswers;

const LINE: usize = 16;
pub(super) const N: usize = 15 + super::ends::COLUMNS;
pub(super) fn count(boat: bool) -> u32 {
    u32::try_from(if boat { N } else { LINE }).expect("small dock query")
}
fn supports(i: usize) -> bool {
    !(4..15).contains(&i)
}
// Inside the thinnest part of the punctured stave. The stream
// continues through the bore to the outside of its curved surface.
pub(in crate::floating) const NOZZLE: f64 = super::BARREL_RADIUS + 0.021;
const DX: f64 = 0.16;

pub(super) struct Columns {
    points: [[f64; 2]; N],
    boat: bool,
}

impl Columns {
    pub(super) fn new(boat: bool) -> Self {
        let mut points = std::array::from_fn(|i| [0.0, NOZZLE + DX * i as f64]);
        if boat {
            points[15..].copy_from_slice(&super::ends::columns().map(|column| column.place));
            points[..4].copy_from_slice(&super::hydrostatics::STATIONS);
            points[4..7].copy_from_slice(&HOLE_X.map(|x| [x, -0.8]));
            points[7..15].copy_from_slice(&super::RAIL.map(|[x, z, _]| [x, z]));
        }
        Self { points, boat }
    }

    fn active(&self) -> &[[f64; 2]] {
        &self.points[..if self.boat { N } else { LINE }]
    }

    #[expect(
        clippy::cast_possible_truncation,
        reason = "query columns in GPU metres"
    )]
    pub(super) fn request(&self, tick: u64, generation: u32) -> BodyQuery {
        BodyQuery {
            id: 1,
            generation,
            points: self
                .active()
                .iter()
                .enumerate()
                .map(|(i, position)| QueryPoint {
                    position: position.map(|c| c as f32),
                    radius: if self.boat && i < 4 { 0.38 } else { 0.07 },
                    use_tick: tick.saturating_add(2),
                })
                .collect(),
        }
    }

    pub(super) fn read(
        &self,
        answer: Option<&BodyAnswers>,
        mut fallback: impl FnMut([f64; 2]) -> f64,
    ) -> [f64; N] {
        let mut values = [0.0; N];
        for (i, &[x, z]) in self.active().iter().enumerate() {
            values[i] = super::super::sample_answer(answer, i, glam::DVec3::new(x, 0.0, z))
                .filter(|(s, _)| s.wet)
                .map_or_else(
                    || fallback([x, z]),
                    |(s, _)| {
                        // This moored boat is the only wake source. Evaluate
                        // its restoring force from incident water. Feeding its
                        // own delayed radiation straight back into buoyancy
                        // creates a positive feedback loop. Ports and rails
                        // still exchange with the actual surrounding surface.
                        let own = if self.boat && supports(i) {
                            answer.map_or(0.0, |a| f64::from(a.points[i].wake_height))
                        } else {
                            0.0
                        };
                        s.sample.height - own
                    },
                );
        }
        values
    }
}

#[derive(Clone, Copy, Default)]
pub(super) struct ProbeLine(pub [f64; N]);

impl ProbeLine {
    #[expect(
        clippy::cast_sign_loss,
        clippy::cast_possible_truncation,
        reason = "bounded receiver track"
    )]
    fn surface(self, z: f64) -> f64 {
        let x = ((z - NOZZLE) / DX).clamp(0.0, (LINE - 1) as f64);
        let i = (x as usize).min(LINE - 2);
        (self.0[i + 1] - self.0[i]).mul_add(x - i as f64, self.0[i])
    }
}

impl Snapshot {
    pub(in crate::floating) fn port_level(self, i: usize) -> f64 {
        super::SILL[i] + 0.5 * self.areas[i] / super::PORT_WIDTH
    }

    pub(in crate::floating) fn spill_at(self, i: usize, u: f64) -> [f64; 3] {
        // Specific discharge q over a broad rail. At critical depth
        // u² = g h, while u h = q. Continue the nappe in free fall.
        // Quadratic partition of unity, with no transfer around
        // corners. Preserves the integral along each side separately.
        let mut flow = self.over[i];
        if i < 6 {
            if !i.is_multiple_of(3) {
                flow += 0.5 * (1.0 - u).powi(2) * (self.over[i - 1] - self.over[i]);
            }
            if i % 3 < 2 {
                flow += 0.5 * u * u * (self.over[i + 1] - self.over[i]);
            }
        }
        let q = flow / super::RAIL[i][2];
        let h = (q * q / GRAVITY).cbrt();
        let speed = (GRAVITY * h).sqrt();
        let drop = (SIDE + h - super::FLOOR - self.depth).max(0.0);
        [h, speed, (2.0 * drop / GRAVITY).sqrt()]
    }

    // Project the accepted packets into the tank at the predicted
    // footprint, including the vertical momentum of a free jet.
    pub(super) fn transfers(
        self,
        receipt: &thrum_water_model::Exchange<11>,
    ) -> [thrum_water_model::SurfaceTransfer; 11] {
        use thrum_water_model::SurfaceTransfer;
        std::array::from_fn(|i| {
            let volume_m3 = receipt.transferred_m3[i];
            if volume_m3 == 0.0 {
                return SurfaceTransfer::default();
            }
            let speed = receipt.speeds_mps[i].max(0.0);
            if i < 3 {
                let height = self.port_level(i) - self.depth;
                let (downward_mps, range) = if height > 0.0 {
                    let fall = (2.0 * GRAVITY * height).sqrt();
                    (fall, speed * fall / GRAVITY)
                } else {
                    (0.0, 0.0)
                };
                SurfaceTransfer {
                    position: [HOLE_X[i], (range - 0.69).min(0.7)],
                    volume_m3,
                    downward_mps,
                    planar_mps: [0., speed],
                    immersion_m: (-height).max(0.),
                    radius_m: (self.areas[i] / std::f64::consts::PI)
                        .sqrt()
                        .hypot(height.min(0.0)),
                }
            } else {
                let [x, z, length] = super::RAIL[i - 3];
                let [_, speed, time] = self.spill_at(i - 3, 0.5);
                let reach = speed * time;
                SurfaceTransfer {
                    position: if i < 9 {
                        [x, (0.7 - reach).max(0.0).copysign(z)]
                    } else {
                        [(1.5 - reach).max(0.0).copysign(x), z]
                    },
                    volume_m3,
                    downward_mps: GRAVITY * time,
                    planar_mps: if i < 9 {
                        [0., -speed.copysign(z)]
                    } else {
                        [-speed.copysign(x), 0.]
                    },
                    immersion_m: 0.,
                    radius_m: length / 12.0_f64.sqrt(),
                }
            }
        })
    }

    fn jet_gap(&self, age: f64, water: ProbeLine) -> f64 {
        BASE + self.sill - 0.5 * GRAVITY * age * age - water.surface(NOZZLE - self.speeds[0] * age)
    }
}

impl Dock {
    // Each released mass lands exactly once, including a closing tail.
    // The recorded contact also clips the visible jet and locates the crown.
    pub(super) fn receive(
        &mut self,
        tick: u64,
        dt: f64,
        water: ProbeLine,
        mut post: impl FnMut(Impulse),
    ) {
        for (id, p) in self.history.iter_mut().enumerate() {
            if p.outflow_kg <= 0.0 || p.landed.is_some() {
                continue;
            }
            let age = self.current.time - p.time;
            let gap = p.jet_gap(age, water);
            if gap > 0.0 {
                continue;
            }
            let start = (age - dt).max(0.0);
            let above = p.jet_gap(start, self.receiver).max(0.0);
            let crossing = start + (age - start) * above / (above - gap).max(f64::EPSILON);
            p.landed = Some(crossing);
            post(Impulse {
                id: id as u64,
                tick,
                place: [0.0, NOZZLE - p.speeds[0] * crossing],
                vertical: p.outflow_kg * GRAVITY * crossing,
                radius: 0.13,
            });
        }
        self.receiver = water;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn falling_tail_crosses_a_sloped_moving_receiver_once_per_transfer() {
        let mut dock = Dock::new(false);
        let mut awaiting = std::collections::BTreeMap::new();
        let dt = 1.0 / 60.0;
        let mut released = 0.0;
        let mut received = 0.0;
        let mut final_release = 0;
        let mut final_arrival = 0;
        for tick in 0_u64..1100 {
            let time = tick as f64 * dt;
            dock.step(dt, &[0.0; N], tick < 150, u8::from(tick >= 190), 0.29);
            let parcel = dock.current;
            if parcel.outflow_kg > 0.0 {
                final_release = tick;
                released += parcel.outflow_kg;
                awaiting.insert(tick, parcel);
            }
            let surface = |z: f64, t: f64| 0.045 * z + 0.07 * (t * 2.7).sin();
            let line = ProbeLine(std::array::from_fn(|i| {
                surface(NOZZLE + i as f64 * DX, time)
            }));
            dock.receive(tick, dt, line, |hit| {
                let p = awaiting
                    .remove(&(tick - hit.id))
                    .expect("each receipt exactly once");
                let age = hit.vertical / (p.outflow_kg * GRAVITY);
                let height = BASE + p.sill - 0.5 * GRAVITY * age * age;
                let crossing_time = (tick - hit.id) as f64 * dt + age;
                assert!((crossing_time - time).abs() <= dt + 1e-10);
                assert!((height - surface(hit.place[1], crossing_time)).abs() < 0.0005);
                assert!((hit.place[1] - NOZZLE + p.speeds[0] * age).abs() < 1e-10);
                final_arrival = tick;
                received += p.outflow_kg;
            });
        }
        assert!(awaiting.is_empty() && released > 80.0 && final_arrival > final_release);
        assert!((released - received).abs() < 1e-9);
        assert!((dock.current.depth - 0.29).abs() < 1e-9);
    }

    #[test]
    fn flooded_boat_keeps_returning_its_integrated_load_as_the_rail_submerges() {
        let mut dock = Dock::new(true);
        let mut previous = crate::floating::dock::Reaction::rest().pressures(dock.current);
        let mut crossed = false;
        for _ in 0..1200 {
            let net = dock.step(1.0 / 60.0, &[0.0; N], false, 0b111, 0.32);
            let pressure = net.pressures(dock.current);
            let sum = |plates: &[thrum_water::interaction::Waterplane; 6]| {
                plates.iter().map(|p| p.force).sum::<f64>()
            };
            let force = sum(&pressure);
            assert!((force - net.force).abs() < 1e-10);
            for k in 0..2 {
                let moment = pressure.iter().map(|p| p.place[k] * p.force).sum::<f64>();
                assert!((moment - net.moments[k]).abs() < 1e-10);
            }
            if dock.previous.bottom + SIDE >= 0.0 && dock.current.bottom + SIDE < 0.0 {
                assert!(force > 0.0 && (force - sum(&previous)).abs() < 0.05 * net.force);
                for (p, old) in pressure.iter().zip(previous) {
                    assert!((p.spread - old.spread).abs() < 0.01);
                }
                crossed = true;
            }
            previous = pressure;
        }
        assert!(crossed && previous.iter().all(|p| p.spread > 1.0));
    }

    #[test]
    fn only_the_overtopped_rail_adds_to_the_same_inventory_as_the_ports() {
        let mut d = Dock::new(true);
        let mut heads = [0.0; N];
        let dt = 1.0 / 60.0;
        d.step(dt, &heads, false, 0, 0.3);
        assert!(d.current.over.iter().all(|v| v.abs() < 1e-14));
        let h = 0.11;
        heads[7] = d.current.bottom + SIDE + h;
        d.step(dt, &heads, false, 0, 0.3);
        let expected = 2.0 / 3.0 * h * (2.0 * GRAVITY * h).sqrt();
        assert!((d.current.over[0] - expected).abs() < 1e-12);
        assert!(d.current.over[1..].iter().all(|q| q.abs() < 1e-12));
        assert!((d.liquid.volume_m3() - expected * dt).abs() < 1e-12);
        let from_rim = d.liquid.volume_m3();
        heads[7] = 0.0;
        d.step(dt, &heads, false, 1, 0.3);
        assert!(d.liquid.volume_m3() > from_rim && d.current.speeds[0] > 0.0);
        heads[7..15].fill(1.0);
        for _ in 0..180 {
            d.step(dt, &heads, false, 3, 0.3);
            assert!(d.current.depth <= SIDE - super::super::FLOOR + 1e-12);
        }
        assert!(d.current.submerged());
    }
}
