//! Lumped river routing. Only the map gauge is state. Preparation integrates active
//! cell columns once. The outlet is linear between the surveyed gauges. The storage
//! curve has extra knots wherever the flooded area changes.
use crate::{BodyKind, Gauge, Map, WaterError};

/// A stage, storage and discharge table for a spring-fed river.
#[derive(Clone, Debug)]
pub struct RiverRouting {
    knots: Vec<Knot>,
}

#[derive(Clone, Copy, Debug)]
struct Knot {
    gauge: f64,
    volume: f64,
    flow: f64,
}

/// A candidate endpoint and its boundary ledger.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RiverStep {
    /// New level to publish through the map's stage gauge, metres.
    pub gauge_m: f64,
    /// Stored volume after the tick, m³.
    pub volume_m3: f64,
    /// Volume accepted at the spring, m³. Any excess stays upstream.
    pub admitted_m3: f64,
    /// Transfer to the receiving body, m³.
    pub delivered_m3: f64,
}

/// Sum piecewise-linear column depths by sweeping their changes of slope once.
/// The chart interpolation in ChartSamples::cell is the source of the breakpoints.
/// Both endpoints are integrated independently to avoid drift between intervals.
#[derive(Default)]
struct Columns {
    start: f64,
    end: f64,
    slope: f64,
}

impl Columns {
    fn include(
        &mut self,
        [a, b]: [f64; 2],
        [low, high]: [f64; 2],
        wet: Option<f64>,
        changes: &mut Vec<(f64, f64)>,
    ) -> Result<(), WaterError> {
        self.start += low.max(0.0);
        self.end += high.max(0.0);
        if low > 0.0 {
            let rate = (high - low) / (b - a);
            self.slope += rate;
            if high < 0.0 {
                // A receding column stops contributing when it meets the bed.
                changes.push((a - low / rate, -rate));
            }
        } else if high > 0.0 {
            let at = wet.unwrap_or(b).clamp(a, b);
            if at >= b {
                // No single stage can represent partial filling of a finite jump.
                return Err(WaterError::new(
                    "routing",
                    "storage must be continuous at the wetting gauge",
                ));
            }
            let rate = high / (b - at);
            if at <= a {
                self.slope += rate;
            } else {
                changes.push((at, rate));
            }
        }
        Ok(())
    }

    fn append(
        self,
        knots: &mut Vec<Knot>,
        changes: &mut [(f64, f64)],
        [a, b]: [f64; 2],
        [qa, qb]: [f64; 2],
        area: f64,
    ) {
        let mut depth = self.start;
        if knots.is_empty() {
            knots.push(Knot {
                gauge: a,
                volume: area * depth,
                flow: qa,
            });
        }
        changes.sort_by(|x, y| x.0.total_cmp(&y.0));
        // A perched spring may have a finite dry interval before the
        // first reach wets. Its outlet stays shut throughout that interval.
        let open = if self.start == 0.0 && qa == 0.0 && self.slope == 0.0 {
            changes.first().map_or(a, |&(at, _)| at.clamp(a, b))
        } else {
            a
        };
        let mut last = a;
        let mut slope = self.slope;
        for &(gauge, delta) in changes.iter() {
            if gauge > last && gauge < b {
                depth += (gauge - last) * slope;
                let flow = qa + (gauge - open).max(0.0) / (b - open) * (qb - qa);
                let volume = area * depth;
                // Two mathematically equal thresholds can differ by an ulp.
                // Keep one knot where neither storage nor flow can distinguish them.
                // Keep the dry endpoint even when the previous knot is also dry.
                if gauge.to_bits() == open.to_bits()
                    || knots.last().is_none_or(|k| {
                        k.volume.to_bits() != volume.to_bits() || k.flow.to_bits() != flow.to_bits()
                    })
                {
                    knots.push(Knot {
                        gauge,
                        volume,
                        flow,
                    });
                }
                last = gauge;
            }
            slope += delta;
        }
        knots.push(Knot {
            gauge: b,
            volume: area * self.end,
            flow: qb,
        });
    }
}

impl RiverRouting {
    /// Integrate the prepared chart columns at each solved gauge, excluding the join
    /// blend into the receiving body. Supply downstream discharges in m³/s in gauge order.
    /// # Errors
    /// Rejects missing or dependent gauges, a clipped range, storage jumps and non-monotone ratings.
    pub fn prepare(map: &Map, index: usize, discharges: &[f64]) -> Result<Self, WaterError> {
        let river = map
            .river(index)
            .ok_or_else(|| WaterError::new("routing", "unknown river"))?;
        let Gauge::Stage(stage) = river.gauge else {
            return Err(WaterError::new(
                &river.name,
                "routing requires an independent stage",
            ));
        };
        let gauges = &river.gauges;
        if gauges.len() < 2
            || gauges.len() != discharges.len()
            || stage.min.to_bits() != gauges[0].to_bits()
            || stage.max.to_bits() != gauges[gauges.len() - 1].to_bits()
        {
            return Err(WaterError::new(
                &river.name,
                "expected one discharge per gauge across the full stage",
            ));
        }
        let bed = map.bed();
        let (_, spacing, _) = bed.lattice();
        let mut knots = Vec::with_capacity(gauges.len());
        let mut changes = Vec::new();
        for (k, pair) in gauges.windows(2).enumerate() {
            let (a, b) = (pair[0], pair[1]);
            let (qa, qb) = (discharges[k], discharges[k + 1]);
            let mut columns = Columns::default();
            changes.clear();
            for samples in &river.charts {
                let Some(BodyKind::Chart(chart)) = map.body(samples.body).map(|body| &body.kind)
                else {
                    return Err(WaterError::new(&river.name, "missing chart"));
                };
                for (i, &inside) in chart.footprint.iter().enumerate() {
                    if !inside {
                        continue;
                    }
                    let ground = bed.heights()[i];
                    let low = samples.samples[k].levels[i] - ground;
                    let high = samples.samples[k + 1].levels[i] - ground;
                    columns.include([a, b], [low, high], samples.wetting[k][i], &mut changes)?;
                }
            }
            columns.append(
                &mut knots,
                &mut changes,
                [a, b],
                [qa, qb],
                spacing * spacing,
            );
        }
        Self::from_knots(knots)
    }

    fn from_knots(knots: Vec<Knot>) -> Result<Self, WaterError> {
        if knots
            .iter()
            .any(|k| !k.volume.is_finite() || !k.flow.is_finite() || k.flow < 0.0)
            || knots.windows(2).any(|p| {
                let dry = p[1].volume == 0.0 && p[1].flow == 0.0;
                p[0].gauge >= p[1].gauge
                    || (!dry && p[0].volume >= p[1].volume)
                    || p[0].flow > p[1].flow
            })
            || knots.last().is_none_or(|k| k.volume <= 0.0)
        {
            return Err(WaterError::new(
                "routing",
                "wet storage must rise and discharge must not fall",
            ));
        }
        Ok(Self { knots })
    }

    fn segment(&self, before: impl Fn(&Knot) -> bool) -> (Knot, Knot) {
        let i = self
            .knots
            .partition_point(before)
            .clamp(1, self.knots.len() - 1);
        (self.knots[i - 1], self.knots[i])
    }

    /// Route a supplied volume over one fixed step. Backward Euler on the monotone outlet
    /// law solves V' + dt Q(V') = V + supply in two binary searches without a cell walk.
    /// At the lowest represented stage, reduce delivery to protect the residual pool.
    /// # Errors
    /// Rejects an out-of-range gauge, invalid time or volume, or overflowing arithmetic.
    pub fn route(
        &self,
        gauge_m: f64,
        seconds: f64,
        supply_m3: f64,
    ) -> Result<RiverStep, WaterError> {
        let (low, high) = self.segment(|k| k.gauge < gauge_m);
        if !(low.gauge..=high.gauge).contains(&gauge_m)
            || seconds <= 0.0
            || !seconds.is_finite()
            || !supply_m3.is_finite()
            || supply_m3 < 0.0
        {
            return Err(WaterError::new("routing", "invalid stage, time or supply"));
        }
        let fraction = (gauge_m - low.gauge) / (high.gauge - low.gauge);
        let stored = low.volume + fraction * (high.volume - low.volume);
        let available = stored + supply_m3;
        if available == 0.0 {
            return Ok(RiverStep {
                gauge_m,
                volume_m3: 0.0,
                admitted_m3: 0.0,
                delivered_m3: 0.0,
            });
        }
        let required = |k: &Knot| k.volume + seconds * k.flow;
        let (a, b) = self.segment(|k| required(k) < available);
        let span = required(&b) - required(&a);
        if !available.is_finite() || !span.is_finite() || span <= 0.0 {
            return Err(WaterError::new("routing", "unrepresentable flux"));
        }
        let weight = ((available - required(&a)) / span).clamp(0.0, 1.0);
        let volume_m3 = a.volume + weight * (b.volume - a.volume);
        let admitted_m3 = supply_m3.min((required(&b) - stored).max(0.0));
        Ok(RiverStep {
            gauge_m: a.gauge + weight * (b.gauge - a.gauge),
            volume_m3,
            admitted_m3,
            delivered_m3: (stored + admitted_m3 - volume_m3).max(0.0),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_closed_spring_carries_no_flow_up_to_the_first_wet_cell() {
        let mut columns = Columns::default();
        let mut changes = Vec::new();
        columns
            .include([2., 4.], [-0.1, 2.0], Some(3.), &mut changes)
            .unwrap();
        columns
            .include([2., 4.], [-0.3, 1.0], Some(3.5), &mut changes)
            .unwrap();
        let mut knots = Vec::new();
        columns.append(&mut knots, &mut changes, [2., 4.], [0.0, 1.0], 1.0);
        let curve = RiverRouting::from_knots(knots).unwrap();
        for gauge in [2.0, 2.2, 2.9, 3.0] {
            let dry = curve.route(gauge, 0.5, 0.0).unwrap();
            assert_eq!(dry.gauge_m.to_bits(), gauge.to_bits());
            assert!(dry.volume_m3 == 0.0 && dry.delivered_m3 == 0.0);
            let wet = curve.route(gauge, 1.0, 0.75).unwrap();
            assert!((wet.gauge_m - 3.25).abs() < 1e-12);
            assert!((wet.volume_m3 - 0.5).abs() < 1e-12);
            assert!((wet.delivered_m3 - 0.25).abs() < 1e-12);
        }
    }

    #[test]
    fn rise_recession_and_limits_account_for_every_cubic_metre() {
        let curve = RiverRouting::from_knots(vec![
            Knot {
                gauge: 1.0,
                volume: 10.0,
                flow: 1.0,
            },
            Knot {
                gauge: 2.0,
                volume: 20.0,
                flow: 2.0,
            },
            Knot {
                gauge: 3.0,
                volume: 40.0,
                flow: 4.0,
            },
        ])
        .unwrap();
        let mut gauge = 1.0;
        let mut stored = 10.0;
        for supply in [12.0, 70.0, 2.0, 0.0] {
            let step = curve.route(gauge, 1.0, supply).unwrap();
            assert!((stored + step.admitted_m3 - step.delivered_m3 - step.volume_m3).abs() < 1e-12);
            assert!((step.delivered_m3 - step.volume_m3 / 10.0).abs() < 1e-12);
            if supply > 4.0 {
                assert!(step.gauge_m > gauge);
            } else {
                assert!(step.gauge_m < gauge);
            }
            stored = step.volume_m3;
            gauge = step.gauge_m;
        }
        let empty = curve.route(gauge, 100.0, 0.0).unwrap();
        assert!((empty.gauge_m - 1.0).abs() < 1e-12);
        assert!((empty.delivered_m3 - stored + 10.0).abs() < 1e-12);
        assert!(curve.route(gauge, 1.0, f64::NAN).is_err());
    }
}
