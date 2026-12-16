//! A tap reserves headroom for its falling stream. Only water that has
//! actually reached the moving free surface enters the inventory.
mod film;
use super::{
    BARREL_RADIUS, BASE, CAPACITY_HEIGHT, FILL_RATE, GRAVITY, OUTLET_AREA, TAP, TAP_SPEED,
};
use std::collections::VecDeque;
use std::f64::consts::PI;
use thrum_water_model::{Compartment, CylindricalSlosh, Exchange, SurfaceTransfer};

const AREA: f64 = PI * BARREL_RADIUS * BARREL_RADIUS;

pub(in crate::floating) struct Barrel {
    pub(in crate::floating) waves: CylindricalSlosh<13, 56>,
    pub(in crate::floating) film: film::Film,
    pub(in crate::floating) tap: super::tap::Tap,
    // Preserve the last interval for interpolation. Only the part
    // above the landing time still occupies the falling stream.
    landed_until: f64,
    pending: VecDeque<[f64; 2]>,
}

impl Barrel {
    pub(super) fn new() -> Self {
        Self {
            waves: CylindricalSlosh::new(BARREL_RADIUS).expect("barrel geometry"),
            tap: super::tap::Tap::new(),
            film: film::Film::new(),
            landed_until: 0.,
            pending: VecDeque::with_capacity(16),
        }
    }

    pub(in crate::floating) fn releases(&self) -> impl Iterator<Item = [f64; 2]> + '_ {
        self.pending.iter().copied()
    }

    pub(super) fn airborne(&self) -> f64 {
        FILL_RATE
            * self
                .pending
                .iter()
                .map(|&[a, b]| b - self.landed_until.clamp(a, b))
                .sum::<f64>()
    }

    fn arrive(&mut self, time: f64, depth: f64) -> f64 {
        let mut volume = 0.;
        // The moving mean shortens the flight. The derivative of the
        // admitted height is bounded by Q / (area * nozzle speed) < 0.042.
        let mut until = time;
        for _ in 0..12 {
            let h = TAP[1] - BASE - depth - volume / AREA;
            let speed = (TAP_SPEED * TAP_SPEED + 2. * GRAVITY * h).sqrt();
            until = time - 2. * h / (speed + TAP_SPEED);
            let accepted = FILL_RATE
                * self
                    .pending
                    .iter()
                    .map(|&[a, b]| until.clamp(a, b) - self.landed_until.clamp(a, b))
                    .sum::<f64>();
            if volume.to_bits() == accepted.to_bits() {
                break;
            }
            volume = accepted;
        }
        self.landed_until = until.max(self.landed_until);
        volume
    }

    pub(super) fn advance(
        &mut self,
        liquid: &mut Compartment,
        time: f64,
        dt: f64,
        fill: bool,
        out: &Exchange<11>,
        sill: f64,
    ) -> (f64, f64) {
        while self
            .pending
            .front()
            .is_some_and(|&[_, end]| end <= self.landed_until)
        {
            self.pending.pop_front();
        }
        let mut launched = 0.;
        if fill {
            let space = AREA * CAPACITY_HEIGHT - liquid.volume_m3() - self.airborne();
            if space > f64::EPSILON {
                let end = time + dt.min(space / FILL_RATE);
                if let Some(tail) = self
                    .pending
                    .back_mut()
                    .filter(|v| v[1].to_bits() == time.to_bits())
                {
                    tail[1] = end;
                } else {
                    self.pending.push_back([time, end]);
                }
                launched = FILL_RATE * (end - time);
            }
        }
        let last = self.landed_until;
        let admitted = self.arrive(time + dt, liquid.depth_m());
        let arrived = liquid
            .advance(dt, admitted, [])
            .expect("barrel supply")
            .supplied_m3;
        let head = TAP[1] - BASE - liquid.depth_m();
        let speed = (TAP_SPEED * TAP_SPEED + 2. * GRAVITY * head).sqrt();
        // Sample the centre of mass of the arriving packet, including
        // partial ticks cut by the main valve.
        let mut moment = 0.;
        let mut duration = 0.;
        for [start, end] in self.releases() {
            let (a, b) = (start.max(last), end.min(self.landed_until));
            if b > a {
                moment += (b - a) * a.midpoint(b);
                duration += b - a;
            }
        }
        let age = 2. * head / (speed + TAP_SPEED);
        let release = if duration > 0. {
            moment / duration
        } else {
            time
        };
        let aim = self.tap.trajectory(release, age);
        // One axis of a uniform circular footprint has variance r²/4.
        let incoming = SurfaceTransfer {
            position: [aim[0], aim[2]],
            planar_mps: [(aim[0] - TAP[0]) / age, (aim[2] - TAP[2]) / age],
            volume_m3: arrived,
            downward_mps: speed,
            radius_m: 0.5 * (FILL_RATE / (PI * speed)).sqrt(),
            ..SurfaceTransfer::default()
        };
        let outgoing = SurfaceTransfer {
            position: [0., BARREL_RADIUS],
            volume_m3: out.transferred_m3[0],
            immersion_m: (liquid.depth_m() - sill).max(0.),
            radius_m: 0.5 * (OUTLET_AREA / PI).sqrt(),
            ..SurfaceTransfer::default()
        };
        self.waves
            .advance(dt, liquid, &[incoming, outgoing])
            .expect("accepted cylinder transfers");
        let share = self.tap.air_share(age, 2. * incoming.radius_m);
        self.film
            .advance(dt, liquid.depth_m(), &self.waves, incoming, share);
        (launched / dt, arrived)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::floating::dock::{Dock, contact};

    #[test]
    fn tap_arrival_follows_the_moving_fill_and_all_launched_water_is_accounted_for() {
        for hz in [30, 60, 120] {
            let mut dock = Dock::new(false);
            let dt = 1. / f64::from(hz);
            let mut sent = 0.;
            let mut drained = 0.;
            let mut sloshed = false;
            for i in 0..10 * hz {
                let fill = i < hz || (i >= 2 * hz && i < 6 * hz && (i > 3 * hz || i % 2 == 0));
                dock.step(dt, &[0.; contact::N], fill, u8::from(i > 5 * hz), 0.32);
                let b = dock.barrel.as_ref().unwrap();
                let s = dock.current;
                sent += s.supply_m3_s * dt;
                drained += s.outflow_kg / thrum_water_model::WATER_DENSITY;
                assert!((dock.liquid.volume_m3() + b.airborne() + drained - sent).abs() < 2e-13);
                if i < hz {
                    let age = s.time - s.depth * AREA / FILL_RATE;
                    let top = TAP[1] - age * (TAP_SPEED + 0.5 * GRAVITY * age);
                    if top > BASE + 1e-10 && s.depth == 0. {
                        assert!(b.waves.field(1.).iter().flatten().all(|v| v[1] == 0.));
                    } else {
                        assert!((BASE + s.depth - top).abs() < 1e-11);
                        sloshed |= b
                            .waves
                            .field(1.)
                            .iter()
                            .flatten()
                            .any(|v| v[1].abs() > 1e-5);
                    }
                }
                if i == 5 * hz {
                    assert!((s.depth - CAPACITY_HEIGHT).abs() < 1e-12);
                }
            }
            assert!(sloshed && drained > 0. && dock.barrel.as_ref().unwrap().pending.is_empty());
        }
    }
}
