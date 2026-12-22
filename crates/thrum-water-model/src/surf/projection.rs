//! Cull only where a vertex cannot reach the requested column.
use super::{SurfSheet, smooth, swash_fade};
use crate::{BodyKind, BreakerRun, Row, WaterError, cut, limit};
use thrum_sea_model::Component;

impl BreakerRun {
    pub(super) fn blended_sample<const VERTICAL: bool>(
        &self,
        rest: [f64; 2],
        time: f64,
        wave: Component,
        row: Row,
        depth: f64,
        survey: f64,
    ) -> ([f64; 4], f64, f64) {
        if survey == 0.0 || (row.level - self.incident().1).abs() >= 0.0001 {
            return ([0.; 4], 0., 0.);
        }
        let gain = survey * row.gains[0].clamp(0., 1.);
        let (q, weight) = if depth > 0. {
            let (q, w) = self.sample::<VERTICAL>(rest, time, wave);
            (q, w * gain * smooth(depth / self.grid().1))
        } else {
            ([0.; 4], 0.)
        };
        let Some(strip) = self.runup() else {
            return (q, weight, 0.);
        };
        let (uv, blend) = strip.coordinates(self, rest);
        let wet = blend * gain;
        if wet == 0. {
            return (q, weight, 0.);
        }
        let total = weight * (1. - wet) + wet;
        let part = wet / total;
        // A rolling face can return over the same column. The
        // projected cut and the full sample use the identical offset.
        let ([h, u, v, _], turn) = strip.sample::<VERTICAL>(self, uv, time, wave);
        let target = [turn, h - depth, u, 0.];
        (
            std::array::from_fn(|i| q[i] + part * (target[i] - q[i])),
            total,
            v * part,
        )
    }
}

impl SurfSheet<'_> {
    // The prepared section fixes the centre clock. Move the rest of the
    // front by the change relative to that transect, just as for refraction.
    pub(super) fn arrival(
        &self,
        run: &BreakerRun,
        mut wave: Component,
        p: [f64; 2],
        time: f64,
    ) -> Component {
        if self.inlet[0][3] == 0. {
            return wave;
        }
        let ([x, z], [a, b]) = run.transect();
        let side = a * (p[1] - z) - b * (p[0] - x);
        for [k, w, phase, gain] in self.inlet {
            let at = phase - w * (time - self.time);
            wave.phase += gain * ((at + k * side).sin() - at.sin());
        }
        wave
    }

    pub(super) fn column(
        &self,
        point: [f64; 2],
        overall: f64,
    ) -> Result<crate::Column, WaterError> {
        let profile = &self.surf.profile;
        if self.map.bodies.len() != 1
            || !matches!(
                self.map.bodies[0].kind,
                BodyKind::Sea | BodyKind::Basin { .. }
            )
        {
            return cut(self, point, profile.cut);
        }
        let row = self.map.row(self.body, point);
        let waves = &self.field.layers[0];
        let swash = limit(row, 0.0, self.variances, self.map.profile).swash_depth;
        let chop = waves.choppiness();
        let throw = self.surf.max_throw;
        // Sum |a| <= sqrt(2N) sigma. The very same amplitudes
        // enter the limiter in kinematics, so scale*sum |a| is
        // bounded even before evaluating shoaling, phase and lag.
        let count = waves
            .components()
            .iter()
            .filter(|c| c.amplitude != 0.0)
            .count();
        let scale = 0.15 * (2.0 * count as f64).sqrt();
        let bore = 0.5 * profile.breaker_ratio * profile.section.bore_index();
        // Match the final nonzero incident component, exactly as in kinematics.
        let incident = profile.section.breaker().and_then(|run| {
            waves
                .components()
                .iter()
                .rev()
                .copied()
                .find(|c| c.amplitude != 0.0 && run.matches(*c))
                .map(|w| (run, w))
        });
        let landing = |p| {
            let Some(bed) = self.map.bed.height(p) else {
                return (p, f64::INFINITY);
            };
            let depth = row.level - bed;
            if depth + swash <= 0.0 || row.gains[0] == 0.0 {
                return (p, 0.0);
            }
            let amplitude = scale * (depth + swash);
            // Above the bore index the section has zero throw.
            let pitching = amplitude.min(bore * depth.max(profile.lag_floor));
            let radius = amplitude * chop + pitching * throw * swash_fade(depth, swash);
            // The interval is centred on the transported point. Only
            // the part of the displacement left to the spectrum can vary.
            let (offset, weight) = incident.map_or(([0.; 2], 0.), |(run, wave)| {
                let (q, weight, _) = run.blended_sample::<false>(
                    p,
                    self.time,
                    self.arrival(run, wave, p, self.time),
                    row,
                    depth,
                    self.survey(self.body, p),
                );
                (run.transect().1.map(|d| d * q[0] * weight), weight)
            });
            let outer = if depth < 0.85 * swash
                && let Some((_, coverage)) = self.surf.contour(self.map, self.body, p, depth, swash)
            {
                let ordinary = smooth((depth / swash - 0.35) / (0.85 - 0.35));
                1.0 - smooth(coverage) * (1.0 - ordinary) * (1.0 - weight)
            } else {
                1.0
            };
            (
                std::array::from_fn(|i| p[i] + outer * offset[i]),
                radius * (1.0 - weight) * outer,
            )
        };
        cut::cut_projected(self, point, profile.cut, overall, landing)
    }
}

#[cfg(test)]
mod tests;
