//! A near-plane upper bound for water over a graded bed.
use super::{BodyKind, Map, Underwater, short};
use thrum_water_model::Hollows;

/// No horizontal displacement of hollow cells. Their own lattice can be
/// far from the footprint even on maps where the tiled bed is in view.
pub(super) fn hollow_level(h: &Hollows, centre: [f64; 2], radius: [f64; 2]) -> f64 {
    let (origin, step, size) = h.lattice();
    for axis in 0..2 {
        let Ok(count) = u32::try_from(size[axis]) else {
            return f64::INFINITY;
        };
        let end = origin[axis] + step * f64::from(count);
        let pad = 32.
            * f64::from(f32::EPSILON)
            * origin[axis]
                .abs()
                .max(end.abs())
                .max(centre[axis].abs())
                .max(1.);
        if centre[axis] + radius[axis] + pad < origin[axis]
            || centre[axis] - radius[axis] - pad > end
        {
            return f64::NEG_INFINITY;
        }
    }
    h.levels().iter().copied().fold(f64::NEG_INFINITY, f64::max)
}

pub(super) fn present(map: &Map) -> bool {
    (0..)
        .map_while(|i| map.body(i))
        .any(|body| matches!(body.kind, BodyKind::Chart(_)))
}

impl Underwater {
    /// Enclose the same taps as the raster's map row, including a supported
    /// dry bank's origin. Mixed levels and gains are convex combinations.
    /// Without a finite bound the caller runs the cut.
    pub(super) fn chart_ceiling(
        &self,
        map: &Map,
        centre: [f64; 2],
        radius: [f64; 2],
        bands: [f64; 2],
    ) -> Option<f64> {
        let mut level = f64::NEG_INFINITY;
        let mut flow = [0.0_f64; 2];
        let mut wind = [0.0_f64; 4];
        let mut magnitude = 1.0_f64;
        for (id, body) in (0..).map_while(|i| map.body(i).map(|body| (i, body))) {
            for (bound, gain) in wind.iter_mut().zip(body.gains) {
                *bound = bound.max(gain);
            }
            match &body.kind {
                BodyKind::Hollows(h) => {
                    let water = hollow_level(h, centre, radius);
                    level = level.max(water);
                    if water.is_finite() {
                        magnitude = magnitude.max(water.abs());
                    }
                }
                BodyKind::Sea | BodyKind::Basin { .. } => {
                    level = level.max(body.level + body.stage.value);
                    magnitude = magnitude.max(body.level.abs() + body.stage.value.abs());
                }
                BodyKind::Chart(chart) => {
                    let samples = map.river_of(id).and_then(|(river, index)| {
                        let values = &map.river(river)?.charts.get(index)?.samples;
                        let (lo, t) = map.gauge_interval(river);
                        let hi = lo + usize::from(t > 0.);
                        Some(&values[lo..=hi])
                    });
                    let origins = map.support_origins(id);
                    for i in short::bed_taps(map.bed(), centre, radius)? {
                        // A support row can come from an adjacent wet cell
                        // outside the footprint and can itself contain a join.
                        if let Some(origin) = origins[i] {
                            let wet = map.row(id, map.bed().point(origin)).level;
                            level = level.max(wet);
                            magnitude = magnitude.max(wet.abs());
                        }
                        if let Some(c) = samples {
                            for sample in c {
                                let tap = sample.levels[i];
                                level = level.max(tap);
                                magnitude = magnitude.max(tap.abs());
                                for (bound, gain) in flow.iter_mut().zip(sample.gains[i]) {
                                    *bound = bound.max(gain);
                                }
                            }
                        } else {
                            level = level.max(chart.levels[i] + body.stage.value);
                            magnitude =
                                magnitude.max(chart.levels[i].abs() + body.stage.value.abs());
                        }
                    }
                }
            }
        }
        // Currents transport the short bands beyond this footprint. Bound
        // their amplitude over all phases, with no credit for mip roll-off.
        let swell = self.long_amplitude * wind[0];
        let short = self
            .short
            .iter()
            .zip(&wind[1..])
            .map(|(band, g)| band.amplitude * g)
            .sum::<f64>();
        let ripples = flow[0] * bands[0] + flow[1] * bands[1];
        let rounding = 128.0 * f64::from(f32::EPSILON) * magnitude;
        let upper = level + 1.025 * (swell + short + ripples) + rounding;
        upper.is_finite().then_some(upper)
    }
}
