//! A solid drop with one transfer of momentum on first contact. The
//! quiet lake's original 1250 N s inspection is the calibration point.
use glam::DVec3;
use thrum_water::query::{BodyAnswers, BodyQuery, QueryPoint};
use thrum_water_model::{GRAVITY, Impulse, Surface, WATER_DENSITY};
const COLUMN: [f64; 2] = [184.0, 28.0];
const ID: u32 = 9;
const DENSITY: f64 = 2700.0;
const MASS: f64 = 1250.0 / GRAVITY;
const ENTRY_TIME: f64 = 1.0;
pub(super) struct Stone {
    previous: f64,
    bottom: f64,
    downward: f64,
    under: bool,
    held: bool,
    generation: u32,
}

impl Stone {
    pub(super) fn new(level: f64) -> Self {
        let bottom = level + 0.5 * GRAVITY * ENTRY_TIME * ENTRY_TIME;
        Self {
            previous: bottom,
            bottom,
            downward: 0.0,
            under: false,
            held: false,
            generation: 0,
        }
    }

    pub(super) fn radius() -> f64 {
        (3.0 * MASS / (4.0 * std::f64::consts::PI * DENSITY)).cbrt()
    }

    pub(super) fn centre(&self, alpha: f64) -> DVec3 {
        let y = (self.bottom - self.previous).mul_add(alpha, self.previous);
        DVec3::new(COLUMN[0], y + Self::radius(), COLUMN[1])
    }
    pub(super) fn request(&self, tick: u64) -> BodyQuery {
        BodyQuery {
            id: ID,
            generation: self.generation,
            points: vec![QueryPoint {
                position: [184.0, 28.0],
                radius: 0.22,
                use_tick: tick + 2,
            }],
        }
    }
    pub(super) fn step(
        &mut self,
        tick: u64,
        dt: f64,
        release: bool,
        answers: &[BodyAnswers],
        fallback: impl FnOnce([f64; 2]) -> (Surface, Option<f64>),
    ) -> Option<Impulse> {
        let answer = answers
            .iter()
            .find(|r| r.id == ID && r.generation == self.generation);
        let (surface, bed) =
            super::sample_answer(answer, 0, self.centre(1.0)).unwrap_or_else(|| fallback(COLUMN));
        if tick == 0 || (release && !self.held) {
            let generation = self.generation.wrapping_add(1);
            *self = Self::new(surface.sample.height);
            self.generation = generation;
            self.held = release;
            return None;
        }
        self.held = release;
        self.previous = self.bottom;
        if self.under {
            // Sink under weight minus displacement and quadratic drag.
            let relative = self.downward + surface.sample.velocity[1];
            let area = std::f64::consts::PI * Self::radius().powi(2);
            let drag = 0.5 * WATER_DENSITY * area * 0.47 * relative * relative.abs() / MASS;
            self.downward += dt * (GRAVITY * (1.0 - WATER_DENSITY / DENSITY) - drag);
            self.bottom -= self.downward * dt;
        } else {
            self.bottom -= dt * (self.downward + 0.5 * GRAVITY * dt);
            self.downward += GRAVITY * dt;
            let surface_y = surface.sample.height;
            if surface.wet && self.bottom <= surface_y + 1e-10 {
                let speed = (self.downward + surface.sample.velocity[1]).max(0.0);
                self.under = true;
                self.bottom = surface_y;
                self.downward = -surface.sample.velocity[1];
                return Some(Impulse {
                    id: u64::from(self.generation),
                    place: COLUMN,
                    tick,
                    vertical: MASS * speed,
                    radius: 0.58,
                });
            }
        }
        if let Some(bed) = bed.filter(|h| self.bottom <= *h) {
            self.bottom = bed;
            self.downward = 0.0;
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn one_momentum_transfer_per_entry_including_a_held_control() {
        let surface = |_| {
            (
                Surface {
                    wet: true,
                    body: Some(0),
                    ..Surface::default()
                },
                Some(-2.0),
            )
        };
        let mut stone = Stone::new(0.0);
        let mut hits = Vec::new();
        for tick in 0..400 {
            if let Some(hit) =
                stone.step(tick, 1.0 / 60.0, (160..350).contains(&tick), &[], surface)
            {
                hits.push(hit);
            }
            assert!(stone.bottom >= -2.0);
        }
        assert_eq!(hits.len(), 2);
        for (hit, expected) in hits.iter().zip([60, 220]) {
            assert_eq!(hit.tick, expected);
            assert!((hit.vertical - 1250.0).abs() < 1e-8);
        }
        assert!((stone.bottom + 2.0).abs() < 1e-8);
    }
}
