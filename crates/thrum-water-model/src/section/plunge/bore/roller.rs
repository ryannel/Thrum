//! A diagnostic partition of resolved mechanical energy. A compressive
//! part of the bore can feed unresolved motion. Neither this moment nor
//! the entrained gas contributes hydraulic head or liquid volume.
use super::{Bore, Column, G};

impl Column {
    // Per unit density and plan area. The time-independent bed term
    // g b²/2 makes a motionless lake at zero datum exactly zero.
    fn mechanical(self) -> f64 {
        f64::midpoint(self.q * self.u(), G * (self.h + self.bed).powi(2))
    }
    fn work(self) -> f64 {
        self.q * (0.5 * self.u().powi(2) + G * (self.h + self.bed))
    }
    fn specific(self) -> f64 {
        if self.h > 1.0e-5 {
            self.churn / self.h
        } else {
            0.
        }
    }
}

impl Bore {
    // Same reconstructed face states, signal speed and mass flux as
    // the liquid. The energy flux is the Lax-Friedrichs entropy flux.
    // The existing unresolved stock is a conservative upwind tracer.
    pub(super) fn exchange(&mut self, i: usize, pair: [Column; 2], speed: f64, flux: f64, t: f64) {
        let [a, b] = pair;
        let work = 0.5 * t * (a.work() + b.work() - speed * (b.mechanical() - a.mechanical()));
        self.balance[i] -= work;
        self.balance[i + 1] += work;
        let upstream = self.cells[i + usize::from(flux < 0.)];
        if upstream.h > 1.0e-5 {
            let ratio = t * flux / upstream.h;
            for (j, sign) in [(i, -1.0), (i + 1, 1.0)] {
                self.next[j].churn += sign * ratio * upstream.churn;
                self.next[j].released_at += sign * ratio * upstream.released_at;
                self.next[j].age += sign * ratio * upstream.age;
            }
        }
    }

    pub(super) fn convert(&mut self, seconds: f64) {
        let mut net = 0.;
        let mut available = 0.;
        for (i, p) in self.balance.iter_mut().enumerate() {
            let change = self.cells[i].mechanical() - self.next[i].mechanical();
            net += change;
            let u = self.cells[i].u();
            let converging = self.cells[i.saturating_sub(1)].u() > u
                || u > self.cells[(i + 1).min(self.cells.len() - 1)].u();
            *p = if converging {
                (*p + change).max(0.)
            } else {
                0.
            };
            available += *p;
        }
        // Local entropy errors at bed steps can have either sign.
        // Never credit more than the whole closed tank actually lost.
        let share = net.max(0.).min(available) / available.max(1.0e-24);
        for (i, c) in self.next.iter_mut().enumerate() {
            let injected = share * self.balance[i];
            c.churn = c.churn.max(0.) + injected;
            c.released_at += injected * (i as f64 + 0.5) * self.dx;
            c.age += seconds * (c.churn - 0.5 * injected);
            // Depth-limited turnover. Exact decay of dk/dt=-k^(3/2)/h
            // at fixed water volume through this substep.
            let before = c.churn;
            if c.h <= 1.0e-5 {
                c.churn = 0.;
            } else {
                c.churn /= (1. + 0.5 * seconds * c.specific().sqrt() / c.h).powi(2);
            }
            let keep = c.churn / before.max(1.0e-24);
            c.released_at *= keep;
            c.age *= keep;
            self.spent[i] += before - c.churn;
        }
    }

    pub(in crate::section::plunge) fn roller(
        &self,
        n: usize,
        dt: f64,
    ) -> impl Iterator<Item = [f64; 4]> + '_ {
        // Fixed horizontal nodes, matching the foam carrier. The liquid
        // mass in the two half cells determines the mean specific energy.
        (0..=n).map(move |i| {
            let j = i.saturating_sub(1);
            let (a, b) = (self.cells[j], self.cells[i]);
            let h = (a.h + b.h).max(1.0e-5);
            [
                (a.churn + b.churn) / h,
                self.spent[j].midpoint(self.spent[i]) / dt,
                (a.released_at + b.released_at) / h,
                (a.age + b.age) / h,
            ]
        })
    }
}

#[cfg(test)]
mod tests {
    use super::super::Node;
    use super::*;
    #[test]
    fn roller_spends_no_more_than_the_measured_loss_and_keeps_the_liquid() {
        let top = [Node::new(0., 0., 0.), Node::new(48., 0., 0.)];
        let mut flow = Bore::project(&top, &[0.], &[-1.; 96], 0.5);
        let budget = |b: &Bore| {
            b.cells
                .iter()
                .map(|c| c.mechanical() + c.churn)
                .sum::<f64>()
        };
        for c in &mut flow.cells[..48] {
            c.h = 2.;
            c.q = 3.;
        }
        let initial = budget(&flow);
        let mut spent = 0.;
        for _ in 0..96 {
            assert!(flow.advance(0.025));
            spent += flow.spent.iter().sum::<f64>();
            assert!(budget(&flow) + spent <= initial + 1.0e-9);
            assert!(flow.cells.iter().all(|c| c.churn >= 0.));
            assert!((flow.cells.iter().map(|c| c.h).sum::<f64>() - 144.).abs() < 1.0e-9);
        }
        assert!(spent > 0.1);
        assert!(flow.cells.iter().any(|c| c.churn > 0.01));
    }
}
