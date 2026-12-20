//! Draw short waves from the work of the wetted bow. One track for each
//! side advances in water-relative metres at simulation ticks.
mod response;

use super::{DENSITY, Impulse, Kick, Mailbox};
use crate::foam::Contact;
use glam::DVec2;
use std::f64::consts::PI;

/// A powered hull's two bow quarters. Keep this with the simulated hull.
pub struct Entry {
    hull: u32,
    last: Option<u64>,
    tracks: [Track; 2],
    history: response::History,
}

#[derive(Default, Clone, Copy)]
struct Track {
    phase: f64,
    energy: f64,
    number: u64,
}

struct Bow {
    origin: DVec2,
    axis: DVec2,
    velocity: DVec2,
    yaw: f64,
    length: f64,
    beam: f64,
    taper: f64,
    depth: f64,
}

impl Bow {
    fn new(c: Contact, current: [f64; 2]) -> Option<Self> {
        let h = c.hull;
        let drive = c.propeller?;
        let depth = f64::from(drive.depth);
        let [length, beam] = h.extent.map(f64::from);
        let axis = DVec2::from_array(h.forward.map(f64::from)).try_normalize()?;
        let velocity = DVec2::from_array(h.velocity.map(f64::from)) - DVec2::from_array(current);
        let origin = DVec2::from_array(h.place.map(f64::from));
        if ![length, beam, depth, f64::from(h.drag_power)]
            .into_iter()
            .all(|v| v.is_finite() && v > 0.)
            || !origin.is_finite()
            || !velocity.is_finite()
            || !drive.thrust.into_iter().all(f32::is_finite)
            || drive.thrust.into_iter().all(|v| v == 0.)
        {
            return None;
        }
        let [_, _, k, yaw] = c.waterline?.parameters(h.extent)?;
        Some(Self {
            origin,
            axis,
            velocity: DVec2::new(velocity.dot(axis), velocity.dot(axis.perp())),
            yaw: f64::from(yaw),
            length,
            beam,
            taper: f64::from(k),
            depth,
        })
    }

    fn motion(&self, p: DVec2) -> DVec2 {
        self.velocity - self.yaw * p.perp()
    }

    // Centre of entering volume, and an upper budget from the normal
    // kinetic power of that volume. Normals point out of the hull.
    fn flux(&self, side: f64) -> (DVec2, f64) {
        const N: u32 = 16;
        let mut moment = DVec2::ZERO;
        let mut volume = 0.;
        let mut power = 0.;
        let k = self.taper;
        for i in 0..N {
            let x = (f64::from(i) + 0.5) / f64::from(N);
            let w = self.beam * (1. - (1. - k) * x * x - k * x.powi(10));
            let p = DVec2::new(x * self.length, side * w);
            let slope = self.beam / self.length * (2. * (1. - k) * x + 10. * k * x.powi(9));
            let n = DVec2::new(slope, side);
            let swept = self.motion(p).dot(n).max(0.);
            volume += swept;
            moment += p * swept;
            power += swept.powi(3) / n.length_squared();
        }
        if volume == 0. {
            return (DVec2::ZERO, 0.);
        }
        let scale = 0.5 * f64::from(DENSITY) * self.depth * self.length / f64::from(N);
        (moment / volume, power * scale)
    }
}

impl Entry {
    /// Reserves impulse IDs `2 * hull` and `2 * hull + 1` for this caller.
    #[must_use]
    pub fn new(hull: u32) -> Self {
        Self {
            hull,
            last: None,
            tracks: [Track::default(); 2],
            history: response::History::new(),
        }
    }

    /// Estimate the dynamic head in metres at an x/z force station for
    /// the last posted tick. Sum over emitting hulls before advancing
    /// any of them. Uses up to 192 recent inputs in uniform deep water.
    /// This ignores presentation limits, coasts and changes in depth.
    #[must_use]
    pub fn head(&self, point: [f64; 2]) -> f64 {
        self.history.height(point)
    }

    /// Post once per tick with step seconds and the local x/z current in m/s.
    /// A break in contact drops unspent work. Repeating a tick is harmless.
    pub fn post(&mut self, to: &Mailbox, tick: u64, dt: f64, contact: Contact, current: [f64; 2]) {
        if self.last == Some(tick) {
            return;
        }
        let valid =
            tick != 0 && dt.is_finite() && dt > 0. && current.into_iter().all(f64::is_finite);
        if !valid || self.last != tick.checked_sub(1) {
            self.tracks = [Track::default(); 2];
            self.history.clear();
        }
        self.last = Some(tick);
        if !valid {
            return;
        }
        self.history.advance(dt, current);
        let Some(bow) = Bow::new(contact, current) else {
            self.tracks = [Track::default(); 2];
            return;
        };
        let quarters = [-1., 1.].map(|s| bow.flux(s));
        let budget = f64::from(contact.hull.drag_power) / 32.;
        let share = budget / (quarters[0].1 + quarters[1].1).max(budget);
        let radius = bow.beam / 3.;
        for (i, (centre, power)) in quarters.into_iter().enumerate() {
            let track = &mut self.tracks[i];
            if power <= 0. {
                *track = Track::default();
                continue;
            }
            if track.number == 0 && track.energy == 0. {
                // Stagger the two sides over a diameter.
                track.phase = 0.5 * i as f64;
            }
            track.energy += dt * power * share;
            track.phase += dt * bow.motion(centre).length() / (2. * radius);
            if track.phase < 1. {
                continue;
            }
            track.phase = track.phase.fract();
            let id = 2 * u64::from(self.hull) + i as u64;
            // Golden-angle quadrature cycles the direction of overturn
            // without a repeating comb of crests or a random number stream.
            let turn = PI * (3. - 5_f64.sqrt());
            let angle = turn * (track.number as f64 + 17. * id as f64);
            let (sin, cos) = angle.sin_cos();
            let direction = cos * bow.axis + sin * bow.axis.perp();
            let at = bow.origin + centre.x * bow.axis + centre.y * bow.axis.perp();
            // The still-water energy of two translated opposite Gaussians
            // is at most four times J² / (16 sqrt(pi) rho sigma³).
            let vertical =
                (track.energy * 4. * PI.sqrt() * f64::from(DENSITY) * radius.powi(3)).sqrt();
            let impulse = Impulse {
                id,
                tick,
                place: at.to_array(),
                radius,
                vertical,
            };
            self.history.emit(impulse, direction, dt);
            to.post_kick(Kick {
                impulse,
                couple: Some(direction.as_vec2().to_array()),
            });
            track.energy = 0.;
            track.number += 1;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        foam::{Hull, Propeller, Waterline},
        interaction::Limits,
    };

    fn contact() -> Contact {
        Contact {
            hull: Hull {
                place: [0.; 2],
                forward: [1., 0.],
                extent: [3., 0.75],
                velocity: [6., 0.],
                drag_power: 3200.,
            },
            waterline: Some(Waterline {
                transom: 0.6,
                areas: [4., 3.],
                yaw: 0.,
            }),
            propeller: Some(Propeller {
                thrust: [1000., 0.],
                depth: 0.45,
            }),
        }
    }

    #[test]
    fn drag_limits_paired_waves_and_a_turn_loads_the_outer_bow() {
        let c = contact();
        let mut turn = c;
        turn.waterline.as_mut().unwrap().yaw = 0.6;
        let bow = Bow::new(turn, [0.; 2]).unwrap();
        let (_, port) = bow.flux(-1.);
        let (_, starboard) = bow.flux(1.);
        assert!(port > starboard);
        let mut entry = Entry::new(0);
        let to = Mailbox::new(Limits::default(), false);
        for tick in 1..=60 {
            for _ in 0..2 {
                entry.post(&to, tick, 1. / 60., c, [0.; 2]);
            }
        }
        let pages = to.pages.lock().unwrap();
        let mut spent = 0.;
        let mut count = [0; 2];
        for page in pages.impulses.values() {
            assert_eq!(page.impulses.len(), 1);
            let kick = page.impulses[0];
            let j = kick.impulse;
            assert!(kick.couple.is_some());
            let [x, y] = j.place;
            assert!((x - 2.).abs() < 0.003 && (y.abs() - 0.375).abs() < 0.003);
            assert_eq!(y.is_sign_positive(), j.id == 1);
            count[usize::try_from(j.id).unwrap()] += 1;
            spent += j.vertical.powi(2) / (4. * PI.sqrt() * f64::from(DENSITY) * j.radius.powi(3));
        }
        assert_eq!(count, [12; 2]);
        assert!(spent <= 100. + 1e-8 && spent > 95.);
    }

    #[test]
    fn entry_follows_the_current_and_forgets_unspent_work_after_a_gap() {
        let mut entry = Entry::new(3);
        let c = contact();
        let to = Mailbox::new(Limits::default(), false);
        for tick in 1..=60 {
            entry.post(&to, tick, 1. / 60., c, [6., 0.]);
        }
        for tick in 61..=62 {
            entry.post(&to, tick, 1. / 60., c, [0.; 2]);
        }
        let mut stopped = c;
        stopped.propeller = None;
        entry.post(&to, 63, 1. / 60., stopped, [0.; 2]);
        for tick in [64, 65, 75, 76, 0, 1, 2] {
            entry.post(&to, tick, 1. / 60., c, [0.; 2]);
        }
        assert!(to.pages.lock().unwrap().impulses.is_empty());
        entry.post(&to, 3, 1. / 60., c, [0.; 2]);
        let pages = to.pages.lock().unwrap();
        let first = pages.impulses[&3].impulses[0];
        assert_eq!(first.impulse.id, 7);
        drop(pages);
        let at = [2.25, 0.375];
        assert!(entry.head(at).abs() > 1e-6);
        entry.post(&to, 4, 1. / 60., stopped, [0.; 2]);
        assert!(entry.head(at).abs() > 1e-6);
        entry.post(&to, 0, 1. / 60., c, [0.; 2]);
        assert_eq!(entry.head(at), 0.);
    }
}
