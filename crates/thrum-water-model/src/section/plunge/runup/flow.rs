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
        let [u, v] = self.flux;
        [u * scale, v * scale]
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
        let scale = w.inverse();
        let [u, v] = w.flux;
        Self {
            bed,
            h: w.h,
            velocity: [u * scale, v * scale],
            energy: w.churn * scale,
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
struct Balance {
    change: Water,
    energy: f64,
    outgoing: f64,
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
        let along = |j: usize| plus * l.velocity[j] + minus * r.velocity[j];
        let mut momentum = [along(0), along(1)];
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
    fn move_to<const N: usize>(self, delta: &mut Balance, side: usize, weight: f64) {
        let cell = &mut delta.change;
        delta.outgoing += (-weight * self.mass).max(0.);
        cell.h += weight * self.mass;
        cell.flux[0] += weight * self.momentum[0];
        cell.flux[1] += weight * self.momentum[1];
        cell.flux[N] -= weight * self.pressure[side];
        cell.churn += weight * self.transported;
        delta.energy += weight * self.energy;
    }
}

pub(super) struct Beach {
    size: [usize; 2],
    step: [f64; 2],
    drag: f64,
    bed: Vec<f64>,
    pub(super) water: Vec<Water>,
    state: Vec<State>,
    balance: Vec<Balance>,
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
            balance: vec![Balance::default(); n],
            spent: vec![0.; n],
        }
    }

    // Seed the last cycles on the same shoreline with half a step
    // normal to the beach. Interpolate the departure from rest so
    // even a waterline inside a pair of centres stays still.
    pub(super) fn refine(&mut self) {
        let [nx, ny] = self.size;
        let width = 2 * nx - 1;
        let mut bed = Vec::with_capacity(width * ny);
        let mut water = Vec::with_capacity(width * ny);
        for j in 0..ny {
            for i in j * nx..(j + 1) * nx {
                bed.push(self.bed[i]);
                let a = self.water[i];
                water.push(a);
                if (i + 1).is_multiple_of(nx) {
                    continue;
                }
                let b = self.water[i + 1];
                let mid = f64::midpoint;
                let z = mid(self.bed[i], self.bed[i + 1]);
                bed.push(z);
                let mean = mid(a.h, b.h);
                let still = mid((-self.bed[i]).max(0.), (-self.bed[i + 1]).max(0.));
                let h = (mean + (-z).max(0.) - still).clamp(0., mean);
                let weight = if h > DRY { h / mean } else { 0. };
                water.push(Water {
                    h,
                    flux: std::array::from_fn(|k| weight * mid(a.flux[k], b.flux[k])),
                    churn: weight * mid(a.churn, b.churn),
                });
            }
        }
        let [dx, dz] = self.step;
        *self = Self::new([width, ny], [0.5 * dx, dz], self.drag, bed);
        self.water = water;
    }

    pub(super) fn reaches_edge(&self) -> bool {
        let nx = self.size[0];
        self.water.chunks_exact(nx).any(|line| line[nx - 1].h > DRY)
    }

    fn faces<const N: usize>(&mut self) {
        let [width, _] = self.size;
        let stride = if N == 0 { 1 } else { width };
        let weight = 1. / self.step[N];
        for i in stride..self.water.len() {
            let j = i - stride;
            let (l, r) = (self.state[j], self.state[i]);
            // Most of the strip is dry sand, which exchanges nothing.
            if (l.h <= 0. && r.h <= 0.) || (N == 0 && i % width == 0) {
                continue;
            }
            let f = Transfer::between::<N>(l, r);
            f.move_to::<N>(&mut self.balance[j], 0, -weight);
            f.move_to::<N>(&mut self.balance[i], 1, weight);
        }
    }

    // Open ends along the coast. The landward end must stay dry.
    fn edges(&mut self, incident: &[Water]) -> f64 {
        let [width, rows] = self.size;
        let mut inflow = 0.;
        let t = 1. / self.step[0];
        for (z, &water) in incident.iter().enumerate() {
            let i = z * width;
            let a = self.state[i];
            let ghost = a.driven(State::new(water, a.bed));
            let f = Transfer::between::<0>(ghost, a);
            f.move_to::<0>(&mut self.balance[i], 1, t);
            inflow += t * f.mass;
        }
        let t = 1. / self.step[1];
        for x in 0..width {
            for (j, side, w) in [(x, 1, t), (x + width * (rows - 1), 0, -t)] {
                let q = self.state[j];
                let f = Transfer::between::<1>(q, q);
                f.move_to::<1>(&mut self.balance[j], side, w);
                inflow += w * f.mass;
            }
        }
        inflow
    }
    fn apply(&mut self, dt: f64) {
        let mut lost = 0.;
        let mut positive = 0.;
        for (i, balance) in self.balance.iter_mut().enumerate() {
            let cell = &mut self.water[i];
            let change = balance.change;
            cell.h += dt * change.h;
            cell.flux[0] += dt * change.flux[0];
            cell.flux[1] += dt * change.flux[1];
            cell.churn += dt * change.churn;
            let p = &mut balance.energy;
            *p *= dt;
            let state = State::new(*cell, self.bed[i]);
            *p += self.state[i].mechanical() - state.mechanical();
            lost += *p;
            *p = p.max(0.);
            positive += *p;
            let [u, v] = state.velocity;
            let damp = dt * self.drag * (u * u + v * v).sqrt() * cell.inverse();
            let keep = 1. / (1. + damp);
            cell.flux[0] *= keep;
            cell.flux[1] *= keep;
        }
        let share = (lost / positive.max(1.0e-24)).clamp(0., 1.);
        for ((cell, balance), spent) in self
            .water
            .iter_mut()
            .zip(&self.balance)
            .zip(&mut self.spent)
        {
            let available = cell.churn.max(0.) + balance.energy * share;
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
            // The wave speeds bound propagation from both axes.
            // At a draining edge limit the same step by the computed
            // outward flux, including open ends. Positive volume and
            // positive carried energy then survive without help from
            // the next cell. No transfer is clipped or recomputed.
            let mut dt = left.min(0.82 / max_rate.max(0.001));
            self.balance.fill(Balance::default());
            let exchange = self.edges(incident);
            self.faces::<0>();
            self.faces::<1>();
            for (s, f) in self.water.iter().zip(&self.balance) {
                if f.outgoing * dt > 0.9 * s.h {
                    dt = 0.9 * s.h / f.outgoing;
                }
            }
            gain += dt * exchange;
            self.apply(dt);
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
        let across =
            self.bed[i + 2 * usize::from(x + 2 < nx)] - self.bed[i - 2 * usize::from(x > 0)];
        let along =
            self.bed[i + nx * usize::from(z + 1 < ny)] - self.bed[i - nx * usize::from(z > 0)];
        0.5 * across.abs().max(along.abs())
    }

    #[expect(
        clippy::cast_possible_truncation,
        reason = "phase table shared with the single-precision device"
    )]
    pub(super) fn store(
        &self,
        dt: f64,
        table: &mut Vec<[f32; 4]>,
        turns: &mut Vec<f32>,
        reach: f64,
    ) {
        // Keep the original survey centres and signed shoreline
        // samples. Each intervening cell gives half its dissipated
        // energy to each neighbour under trapezoidal integration.
        let nx = self.size[0];
        let mut stations = Vec::with_capacity(nx.div_ceil(2));
        for line in 0..self.size[1] {
            let start = table.len();
            stations.clear();
            for x in (0..nx).step_by(2) {
                let i = nx * line + x;
                let w = self.water[i];
                let left = self.spent[if x > 0 { i - 1 } else { i + 1 }];
                let right = self.spent[if x + 1 < nx { i + 1 } else { i - 1 }];
                let spent = f64::midpoint(self.spent[i], f64::midpoint(left, right));
                let rise = self.relief(i);
                let d = if w.h < 0.5 * rise {
                    (2. * rise * w.h).sqrt() - 0.5 * rise
                } else {
                    w.h
                };
                let [u, v] = w.velocity();
                let sample = [d, u, v, spent / dt];
                stations.push(super::face::Station::new(self.bed[i], rise, sample));
                table.push(sample.map(|v| v as f32));
            }
            super::face::spread(2. * self.step[0], &stations, &mut table[start..]);
            turns.resize(table.len(), 0.);
            super::face::turn(
                2. * self.step[0],
                &stations,
                &table[start..],
                reach,
                &mut turns[start..],
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn refinement_keeps_the_rest_shore_and_restricts_release_by_area() {
        let mut beach = Beach::new([4, 2], [1., 1.], 0., [-0.4, -0.1, 0.2, 0.5].repeat(2));
        beach.refine();
        assert_eq!(beach.size, [7, 2]);
        assert!((beach.step[0] - 0.5).abs() < 1e-14 && (beach.step[1] - 1.).abs() < 1e-14);
        for (i, (w, &z)) in beach.water.iter().zip(&beach.bed).enumerate() {
            assert!((w.h - (-z).max(0.)).abs() < 1e-14);
            assert!(w.flux[0].hypot(w.flux[1]) < 1e-14);
            beach.spent[i] = (i * i) as f64;
        }
        let mut table = Vec::new();
        beach.store(0.25, &mut table, &mut Vec::new(), 1.);
        assert_eq!(table.len(), 8);
        for (row, line) in table.as_chunks::<4>().0.iter().enumerate() {
            let integrate =
                |s: &[f64]| s.windows(2).map(|p| f64::midpoint(p[0], p[1])).sum::<f64>();
            let release = line.map(|v| f64::from(v[3]));
            let original = 0.5 * integrate(&beach.spent[row * 7..row * 7 + 7]);
            assert!((0.25 * integrate(&release) - original).abs() < 1e-12);
        }
    }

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
