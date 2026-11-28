//! A fall's clearance over the full range of the receiving map row.
use crate::{Below, BodyKind, End, Fall, FallSamples, Gauge, Map, Stage, WaterError};

#[derive(Clone, Copy)]
struct Clearance {
    foot: [f64; 2],
    lip: f64,
}

impl Clearance {
    fn between(self, next: Self, weight: f64) -> Self {
        let mix = |a, b| a * (1.0 - weight) + b * weight;
        Self {
            foot: std::array::from_fn(|axis| mix(self.foot[axis], next.foot[axis])),
            lip: mix(self.lip, next.lip),
        }
    }
}

#[derive(Clone, Copy, Eq, Ord, PartialEq, PartialOrd)]
enum Control {
    Stage(usize),
    Gauge(usize),
}

impl Control {
    fn stage(self, map: &mut Map) -> &mut Stage {
        match self {
            Self::Stage(body) => &mut map.bodies[body].stage,
            Self::Gauge(river) => {
                let Gauge::Stage(stage) = &mut map.rivers[river].gauge else {
                    unreachable!("a spring gauge owns its stage")
                };
                stage
            }
        }
    }
}

impl Map {
    /// Refuse falls whose receiving water can reach the lip, including
    /// where the foot moves between recorded gauge samples.
    /// # Errors
    /// Names a drowned fall or a missing receiving body or path.
    pub fn validate_falls(&self, samples: &FallSamples) -> Result<(), WaterError> {
        for fall in samples.record_sets().flatten() {
            self.validate_fall(fall)?;
        }
        let mut map = self.clone();
        for (lower, upper) in samples.record_sets().zip(samples.record_sets().skip(1)) {
            for a in lower {
                if let Some(b) = upper.iter().find(|fall| fall.name == a.name) {
                    map.validate_foot_sweeps(a, b)?;
                }
            }
        }
        Ok(())
    }

    /// Check a fall against the receiving row over the map's declared ranges.
    /// # Errors
    /// Names a drowned fall or a missing receiving body or path.
    pub fn validate_fall(&self, fall: &Fall) -> Result<(), WaterError> {
        let mut map = self.clone();
        for segment in &fall.segments {
            let (Some(lip), Some(foot)) = (segment.path.first(), segment.path.last()) else {
                return Err(WaterError::new(&fall.name, "fall has no path"));
            };
            let point = Clearance {
                foot: foot.place,
                lip: lip.height,
            };
            map.validate_clearance(&fall.name, &segment.below, [point; 2])?;
        }
        Ok(())
    }

    fn validate_foot_sweeps(&mut self, a: &Fall, b: &Fall) -> Result<(), WaterError> {
        for lower in &a.segments {
            let Some(upper) = b.segments.iter().find(|s| s.id == lower.id) else {
                continue;
            };
            // Records were checked above. Shared segments mix both path
            // endpoints linearly and switch receiver halfway through.
            let endpoints = [lower, upper].map(|s| Clearance {
                foot: s.path.last().expect("checked path").place,
                lip: s.path[0].height,
            });
            let [start, end] = endpoints;
            if start.foot.map(f64::to_bits) == end.foot.map(f64::to_bits)
                && lower.below == upper.below
            {
                continue;
            }
            if lower.below == upper.below {
                self.validate_clearance(&a.name, &lower.below, endpoints)?;
            } else {
                let middle = start.between(end, 0.5);
                self.validate_clearance(&a.name, &lower.below, [start, middle])?;
                self.validate_clearance(&a.name, &upper.below, [middle, end])?;
            }
        }
        Ok(())
    }

    fn validate_clearance(
        &mut self,
        fall: &str,
        below: &Below,
        [start, end]: [Clearance; 2],
    ) -> Result<(), WaterError> {
        let (Below::Body(name) | Below::Reach(name)) = below;
        let receiver = self
            .bodies
            .iter()
            .position(|b| b.name == *name)
            .ok_or_else(|| WaterError::new(fall, "fall receiver is missing"))?;
        let mut controls = Vec::new();
        self.fall_controls(receiver, true, &mut controls);
        controls.sort_unstable();
        controls.dedup();
        // Bound one bilinear cell at a time. A high interior lattice
        // sample can be invisible at both ends and at the sweep midpoint.
        let mut stations = vec![0.0, 1.0];
        let (origin, spacing, size) = self.bed.lattice();
        for axis in 0..2 {
            let travel = end.foot[axis] - start.foot[axis];
            if travel.abs() > 0.0 {
                for i in 0..size[axis] {
                    let at = (origin[axis] + i as f64 * spacing - start.foot[axis]) / travel;
                    if 0.0 < at && at < 1.0 {
                        stations.push(at);
                    }
                }
            }
        }
        stations.sort_unstable_by(f64::total_cmp);
        for pair in stations.windows(2) {
            let span = [start.between(end, pair[0]), start.between(end, pair[1])];
            if !self.clears_lip(receiver, span, &controls) {
                return Err(WaterError::new(fall, "receiving water can drown the fall"));
            }
        }
        Ok(())
    }

    fn fall_controls(&self, body: usize, joined: bool, controls: &mut Vec<Control>) {
        if let Some((river, _)) = self.river_of(body) {
            match self.rivers[river].gauge {
                Gauge::Body(id) => controls.push(Control::Stage(id)),
                Gauge::Chart { body, .. } => self.fall_controls(body, false, controls),
                Gauge::Stage(_) => controls.push(Control::Gauge(river)),
            }
        } else {
            controls.push(Control::Stage(body));
        }
        if joined && let BodyKind::Chart(chart) = &self.bodies[body].kind {
            for end in chart.ends.iter().filter(|end| !end.is_brink()) {
                self.fall_controls(end.body, true, controls);
            }
        }
    }

    fn clears_lip(
        &mut self,
        receiver: usize,
        [a, b]: [Clearance; 2],
        controls: &[Control],
    ) -> bool {
        if self.fall_row_bounds(receiver, [a.foot, b.foot])[1] < a.lip.min(b.lip) {
            return true;
        }
        let mut widest = None;
        let mut width = 0.0;
        for &control in controls {
            let stage = control.stage(self);
            stage.value = f64::midpoint(stage.min, stage.max);
            if stage.max - stage.min > width {
                widest = Some(control);
                width = stage.max - stage.min;
            }
        }
        let middle = a.between(b, 0.5);
        if [a, middle, b]
            .into_iter()
            .any(|point| self.row(receiver, point.foot).level >= point.lip)
        {
            return false;
        }
        let travel = (b.foot[0] - a.foot[0]).hypot(b.foot[1] - a.foot[1]);
        let spatial = travel.max((b.lip - a.lip).abs());
        if spatial > 0.0 && spatial >= width {
            let halves_contract = [a, b].into_iter().all(|point| {
                point.foot.map(f64::to_bits) != middle.foot.map(f64::to_bits)
                    || point.lip.to_bits() != middle.lip.to_bits()
            });
            return halves_contract
                && self.clears_lip(receiver, [a, middle], controls)
                && self.clears_lip(receiver, [middle, b], controls);
        }
        let Some(split) = widest else {
            return true;
        };
        let original = *split.stage(self);
        // At this scale a remaining overlap cannot certify clearance. This
        // also closes the search for a lip tangent to an interior maximum.
        if !(original.min < original.value && original.value < original.max) {
            return false;
        }
        split.stage(self).max = original.value;
        let lower = self.clears_lip(receiver, [a, b], controls);
        split.stage(self).min = original.value;
        split.stage(self).max = original.max;
        let upper = lower && self.clears_lip(receiver, [a, b], controls);
        *split.stage(self) = original;
        upper
    }

    fn fall_row_bounds(&self, body: usize, feet: [[f64; 2]; 2]) -> [f64; 2] {
        let [a, b] = feet;
        let own = [a, [a[0], b[1]], [b[0], a[1]], b]
            .into_iter()
            .map(|place| self.chart_level_range(body, place))
            .reduce(|a, b| [a[0].min(b[0]), a[1].max(b[1])])
            .expect("corners of a foot sweep");
        let BodyKind::Chart(chart) = &self.bodies[body].kind else {
            return own;
        };
        let mut row = own;
        let mut total = [1.0, 1.0];
        let mut exact = [f64::INFINITY, f64::NEG_INFINITY];
        for end in chart.ends.iter().filter(|end| !end.is_brink()) {
            let other = self.fall_row_bounds(end.body, feet);
            let [min, max] = self.fall_join_bounds(end, feet, own, other);
            if max >= 1.0 {
                exact = [exact[0].min(other[0]), exact[1].max(other[1])];
            }
            if min >= 1.0 {
                return exact;
            }
            let weight = |w: f64, accumulated: f64| {
                if w >= 1.0 {
                    1.0
                } else {
                    w / (w + (1.0 - w) * accumulated)
                }
            };
            let a = weight(min, total[1]);
            let b = weight(max, total[0]);
            let mix = |x: f64, y: f64, w: f64| x * (1.0 - w) + y * w;
            row = [
                mix(row[0], other[0], a).min(mix(row[0], other[0], b)),
                mix(row[1], other[1], a).max(mix(row[1], other[1], b)),
            ];
            total[0] += min / (1.0 - min);
            total[1] += max / (1.0 - max);
        }
        [row[0].min(exact[0]), row[1].max(exact[1])]
    }

    fn fall_join_bounds(
        &self,
        end: &End,
        [a, b]: [[f64; 2]; 2],
        own: [f64; 2],
        other: [f64; 2],
    ) -> [f64; 2] {
        let middle = [a[0].midpoint(b[0]), a[1].midpoint(b[1])];
        // Distance to the join segment is 1-Lipschitz. The spatial
        // smoothstep has a maximum slope of 1.5 over its unit interval.
        let variation = 0.75 * (b[0] - a[0]).hypot(b[1] - a[1]) / end.length;
        [
            (self.join_weight(end, middle, own[1], other[0]) - variation).max(0.0),
            (self.join_weight(end, middle, own[0], other[1]) + variation).min(1.0),
        ]
    }
}
