//! Conservative, wetting and draining shallow water on the receiving bed.
//! Two horizontal directions, one common step. Hydrostatic reconstruction
//! leaves a lake at rest even at a partially flooded step.
use super::G;

const DRY: f64 = 1.0e-5;

#[derive(Default, Clone, Copy)]
pub(super) struct Water {
    pub(super) h: f64,
    pub(super) flux: [f64; 2],
    // Depth times unresolved kinetic energy per unit mass.
    pub(super) churn: f64,
}

impl Water {
    fn inverse(self) -> f64 {
        if self.h > DRY { self.h.recip() } else { 0. }
    }
    pub(super) fn velocity(self) -> [f64; 2] {
        let scale = self.inverse();
        self.flux.map(|q| q * scale)
    }
}

#[derive(Default, Clone, Copy)]
struct State {
    bed: f64,
    h: f64,
    velocity: [f64; 2],
    energy: f64,
}

impl State {
    fn new(w: Water, bed: f64) -> Self {
        Self {
            bed,
            h: w.h,
            velocity: w.velocity(),
            energy: w.churn * w.inverse(),
        }
    }
    fn mechanical(self) -> f64 {
        let [u, v] = self.velocity;
        self.h * (f64::midpoint(u * u, v * v) + G * (self.bed + 0.5 * self.h))
    }
    // Incoming characteristic from the broken wave and outgoing one
    // from the beach. A retreat can cross the driving line.
    fn driven(self, incoming: Self) -> Self {
        let c = (G * self.h).sqrt();
        let other = (G * incoming.h).sqrt();
        if self.velocity[0] <= -c && c > 0. {
            return self;
        }
        if incoming.velocity[0] >= other {
            return incoming;
        }
        let plus = incoming.velocity[0] + 2. * other;
        let minus = self.velocity[0] - 2. * c;
        let u = f64::midpoint(plus, minus);
        let speed = (0.25 * (plus - minus)).max(0.);
        let upstream = if u > 0. { incoming } else { self };
        Self {
            bed: self.bed,
            h: speed * speed / G,
            velocity: [u, upstream.velocity[1]],
            energy: upstream.energy,
        }
    }
}

#[derive(Default, Clone, Copy)]
struct Transfer {
    mass: f64,
    momentum: [f64; 2],
    pressure: [f64; 2],
    transported: f64,
    energy: f64,
}

impl Transfer {
    // Reconstruct to a common face halfway down the measured grade.
    // Using the higher cell centre as a sill arrests the thin return
    // flow. Bound the depth at either end of a linear cell by twice its
    // mean. The side pressures balance an exactly level free surface.
    fn between<const N: usize>(l: State, r: State) -> Self {
        if l.h <= 0. && r.h <= 0. {
            return Self::default();
        }
        let floor = f64::midpoint(l.bed, r.bed)
            .max(l.bed - l.h)
            .max(r.bed - r.h);
        let a = (l.h + (l.bed - floor)).max(0.);
        let b = (r.h + (r.bed - floor)).max(0.);
        let u = l.velocity[N];
        let v = r.velocity[N];
        let x = (G * a).sqrt();
        let y = (G * b).sqrt();
        let up = (u + x).max(v + y).max(0.);
        let down = (x - u).max(y - v).max(0.);
        let share = up / (up + down).max(1.0e-12);
        let pressure = [0.5 * G * a * a, 0.5 * G * b * b];
        let plus = share * a * (u + down);
        let minus = (1. - share) * b * (v - up);
        let mass = plus + minus;
        let mut momentum = std::array::from_fn(|j| plus * l.velocity[j] + minus * r.velocity[j]);
        momentum[N] += share * pressure[0] + (1. - share) * pressure[1];
        let transported = mass * if mass > 0. { l.energy } else { r.energy };
        let head = |h: f64, [p, q]: [f64; 2]| f64::midpoint(p * p, q * q) + G * (0.5 * h + floor);
        let energy = plus * head(a, l.velocity)
            + minus * head(b, r.velocity)
            + share * u * pressure[0]
            + (1. - share) * v * pressure[1];
        Self {
            mass,
            momentum,
            pressure,
            transported,
            energy,
        }
    }
    fn move_to<const N: usize>(self, cell: &mut Water, work: &mut f64, side: usize, weight: f64) {
        cell.h += weight * self.mass;
        cell.flux[0] += weight * self.momentum[0];
        cell.flux[1] += weight * self.momentum[1];
        cell.flux[N] -= weight * self.pressure[side];
        cell.churn += weight * self.transported;
        *work += weight * self.energy;
    }
}

pub(super) struct Beach {
    size: [usize; 2],
    step: [f64; 2],
    drag: f64,
    bed: Vec<f64>,
    pub(super) water: Vec<Water>,
    state: Vec<State>,
    defect: Vec<f64>,
    pub(super) spent: Vec<f64>,
}

impl Beach {
    pub(super) fn new(size: [usize; 2], step: [f64; 2], drag: f64, bed: Vec<f64>) -> Self {
        let n = bed.len();
        let water = bed
            .iter()
            .map(|&z| Water {
                h: (-z).max(0.),
                ..Default::default()
            })
            .collect();
        Self {
            size,
            step,
            drag,
            bed,
            water,
            state: vec![State::default(); n],
            defect: vec![0.; n],
            spent: vec![0.; n],
        }
    }

    fn faces<const N: usize>(&mut self, dt: f64) {
        let [width, _] = self.size;
        let stride = if N == 0 { 1 } else { width };
        let weight = dt / self.step[N];
        for i in stride..self.water.len() {
            if N == 0 && i % width == 0 {
                continue;
            }
            let j = i - stride;
            let f = Transfer::between::<N>(self.state[j], self.state[i]);
            f.move_to::<N>(&mut self.water[j], &mut self.defect[j], 0, -weight);
            f.move_to::<N>(&mut self.water[i], &mut self.defect[i], 1, weight);
        }
    }

    // Open ends along the coast. The landward end must stay dry.
    fn edges(&mut self, dt: f64, incident: &[Water]) -> f64 {
        let [width, rows] = self.size;
        let mut inflow = 0.;
        let t = dt / self.step[0];
        for (z, &water) in incident.iter().enumerate() {
            let i = z * width;
            let a = self.state[i];
            let ghost = a.driven(State::new(water, a.bed));
            let f = Transfer::between::<0>(ghost, a);
            f.move_to::<0>(&mut self.water[i], &mut self.defect[i], 1, t);
            inflow += t * f.mass;
        }
        let t = dt / self.step[1];
        for x in 0..width {
            for (j, side, w) in [(x, 1, t), (x + width * (rows - 1), 0, -t)] {
                let q = self.state[j];
                let f = Transfer::between::<1>(q, q);
                f.move_to::<1>(&mut self.water[j], &mut self.defect[j], side, w);
                inflow += w * f.mass;
            }
        }
        inflow
    }
    fn loss(&mut self, dt: f64) {
        let mut lost = 0.;
        let mut positive = 0.;
        for (i, p) in self.defect.iter_mut().enumerate() {
            let cell = &mut self.water[i];
            let state = State::new(*cell, self.bed[i]);
            *p += self.state[i].mechanical() - state.mechanical();
            lost += *p;
            *p = p.max(0.);
            positive += *p;
            let [u, v] = state.velocity;
            let damp = dt * self.drag * (u * u + v * v).sqrt() * cell.inverse();
            let keep = 1. / (1. + damp);
            cell.flux = cell.flux.map(|x| x * keep);
        }
        let share = (lost / positive.max(1.0e-24)).clamp(0., 1.);
        for ((cell, &work), spent) in self.water.iter_mut().zip(&self.defect).zip(&mut self.spent) {
            let available = cell.churn.max(0.) + work * share;
            let inv = cell.inverse();
            if inv == 0. {
                cell.churn = 0.;
            } else {
                let rate = (available * inv).sqrt() * inv;
                cell.churn = available / (1. + 0.5 * dt * rate).powi(2);
            }
            *spent += available - cell.churn;
        }
    }

    pub(super) fn advance(&mut self, duration: f64, incident: &[Water]) -> Option<f64> {
        self.spent.fill(0.);
        let mut left = duration;
        let mut gain = 0.;
        for _ in 0..48 {
            // With both signal speeds bounded by m, the two outgoing
            // HLL mass coefficients are at most (m +/- u)/2. Each
            // face has depth <= 2h, so 2*dt*sum(m/dx) <= 0.9 leaves
            // positive depth even if neither neighbour returns water.
            let mut max_u = 0.0_f64;
            let mut max_v = 0.0_f64;
            let mut admit = |s: State| {
                let c = (2.0 * G * s.h).sqrt();
                max_u = max_u.max(s.velocity[0].abs() + c);
                max_v = max_v.max(s.velocity[1].abs() + c);
            };
            for (i, (state, &w)) in self.state.iter_mut().zip(&self.water).enumerate() {
                if !(0.0..1.0e4).contains(&w.h) {
                    return None;
                }
                *state = State::new(w, self.bed[i]);
                admit(*state);
            }
            for (j, &w) in incident.iter().enumerate() {
                let inside = self.state[j * self.size[0]];
                admit(inside.driven(State::new(w, inside.bed)));
            }
            let max_rate = max_u / self.step[0] + max_v / self.step[1];
            let dt = left.min(0.45 / max_rate.max(0.001));
            self.defect.fill(0.);
            gain += self.edges(dt, incident);
            self.faces::<0>(dt);
            self.faces::<1>(dt);
            self.loss(dt);
            left -= dt;
            if left <= 1.0e-12 {
                return Some(gain);
            }
        }
        None
    }
}

impl Beach {
    // At a receding edge a cell can be partly flooded. Solve for the
    // level giving the stored cross-section over a linear bed instead of
    // laying a uniform residual film over every high corner. Use the
    // larger of the two differences as the one-dimensional bed relief.
    fn relief(&self, i: usize) -> f64 {
        let [nx, ny] = self.size;
        let x = i % nx;
        let z = i / nx;
        let across = self.bed[i + usize::from(x + 1 < nx)] - self.bed[i - usize::from(x > 0)];
        let along =
            self.bed[i + nx * usize::from(z + 1 < ny)] - self.bed[i - nx * usize::from(z > 0)];
        0.5 * across.abs().max(along.abs())
    }

    #[expect(
        clippy::cast_possible_truncation,
        reason = "phase table shared with the single-precision device"
    )]
    pub(super) fn store(&self, dt: f64, table: &mut Vec<[f32; 4]>) {
        for (i, w) in self.water.iter().enumerate() {
            let rise = self.relief(i);
            let d = if w.h < 0.5 * rise {
                (2. * rise * w.h).sqrt() - 0.5 * rise
            } else {
                w.h
            };
            let [u, v] = w.velocity();
            table.push([d, u, v, self.spent[i] / dt].map(|v| v as f32));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sloping_dry_boundary_does_not_disturb_still_water() {
        let [nx, ny] = [64, 11];
        let mut bed = Vec::new();
        for j in 0..ny {
            for i in 0..nx {
                let shoal = 0.1 * (j as f64 * 0.46).cos() * (i as f64 * 0.09).sin();
                bed.push(-1. + 0.035 * i as f64 + shoal);
            }
        }
        let mut shore = Beach::new([nx, ny], [0.25, 1.], 0.005, bed);
        let at_rest = shore.water.clone();
        let boundary = vec![at_rest[0]; ny];
        for _ in 0..64 {
            let flux = shore.advance(0.05, &boundary).unwrap();
            assert!(flux.abs() < 1e-12);
        }
        for (&initial, &water) in at_rest.iter().zip(&shore.water) {
            assert!((initial.h - water.h).abs() < 1e-12);
            assert!(water.flux[0].hypot(water.flux[1]) < 1e-12);
            assert!(water.churn.abs() < 1e-12);
        }
    }

    #[test]
    fn a_pulse_climbs_and_drains_with_only_boundary_exchange() {
        let (nx, ny) = (88, 11);
        let bed: Vec<_> = (0..nx * ny)
            .map(|p| {
                let x = (p % nx) as f64;
                let y = (p / nx) as f64;
                -0.75 + 0.025 * x + 0.05 * (0.78 * y).sin() * (x / 30.).min(1.)
            })
            .collect();
        let mut shore = Beach::new([nx, ny], [0.25, 1.], 0.005, bed);
        let volume = |s: &Beach| s.water.iter().map(|w| w.h).sum::<f64>();
        let mut expected = volume(&shore);
        let mut peak = 0.0_f64;
        let mut inward = 0.0_f64;
        let mut seaward = 0.0_f64;
        let mut across = 0.0_f64;
        let strip = nx * 5 + 33;
        // Sixteen seconds includes the return. Check the fast outward
        // flow while the last few centimetres are still draining.
        for i in 0..320 {
            let h = if i < 36 { 1.1 } else { 0.75 };
            let u = if i < 36 { 1.1 } else { 0. };
            let boundary = vec![
                Water {
                    h,
                    flux: [h * u, 0.],
                    churn: 0.
                };
                ny
            ];
            expected += shore.advance(0.05, &boundary).unwrap();
            assert!((expected - volume(&shore)).abs() < 1e-9);
            assert!(shore.water.iter().all(|w| w.h >= 0. && w.churn >= 0.));
            assert!(shore.water.chunks_exact(nx).all(|row| row[nx - 1].h == 0.));
            let w = shore.water[strip];
            if i == 239 {
                assert!(w.h > 0.02 && w.velocity()[0] < -1.);
            }
            let [u, v] = w.velocity();
            peak = peak.max(w.h);
            inward = inward.max(u);
            across = across.max(v.abs());
            seaward = seaward.min(u);
        }
        let last = shore.water[strip].h;
        assert!(
            peak > 0.1 && last < 0.1 * peak,
            "{peak} {last} {inward} {seaward} {across}"
        );
        assert!(inward > 0.5 && seaward < -0.5 && across > 0.02);
    }
}
