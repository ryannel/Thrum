//! Visible mirror receivers on graded water.
use super::{DVec3, Level, LevelKey, Map, lattice_interval};

/// Intersect the clipped reach, refining against the level after joins. A chart
/// may slope through several planes. The map alone decides wet support and ownership.
pub(super) fn hit(
    map: &Map,
    charts: &[Option<[[f64; 2]; 2]>],
    eye: DVec3,
    ray: DVec3,
    mut closest: f64,
) -> Option<(usize, f64, f64)> {
    let mut result = None;
    for (id, bounds) in charts.iter().enumerate() {
        let Some([low, high]) = *bounds else {
            continue;
        };
        let Some((start, end)) = lattice_interval(low, high, eye, ray, 1.0, closest) else {
            continue;
        };
        let mut t = start;
        let mut previous: Option<(f64, f64)> = None;
        for _ in 0..6 {
            let at = eye + ray * t;
            let level = map.supported_row(id, [at.x, at.z]).level;
            let next = (level - eye.y) / ray.y;
            if (level - at.y).abs() <= 0.005 && next >= start && next <= end {
                let p = eye + ray * next;
                if let Some(wet) = map.sample([p.x, p.z])
                    && wet.body == id
                    && wet.depth > 0.0
                    && (wet.row.level - p.y).abs() <= 0.01
                {
                    closest = next;
                    result = Some((id, next, wet.row.level));
                }
                break;
            }
            // The plane estimate converges slowly on a grazing view along
            // the grade. A secant step solves a linear reach in two probes.
            let error = level - at.y;
            let refined = previous
                .and_then(|(old_t, old_error)| {
                    let delta = error - old_error;
                    (delta.abs() > 1e-10).then(|| t - error * (t - old_t) / delta)
                })
                .unwrap_or(next)
                .clamp(start, end);
            if (refined - t).abs() < 1e-9 {
                break;
            }
            previous = Some((t, error));
            t = refined;
        }
    }
    result
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "plane identity uses submitted GPU height bits"
)]
pub(super) fn band(levels: &mut Vec<Level>, body: usize, height: f64, eye: f64) -> usize {
    let step = 0.5;
    let plane = (height / step).round().min((eye / step).floor()) * step;
    let band = (plane as f32 + 0.0).to_bits() as usize;
    if let Some(index) = levels.iter().position(|level| {
        if level.key.hollows {
            return false;
        }
        if level.samples.is_empty() {
            // Fixed bucket boundaries do not depend on receiver traversal order.
            return level.key.band == band;
        }
        (level.height - height).abs() <= 0.48
    }) {
        return index;
    }
    let index = levels.len();
    levels.push(Level {
        key: LevelKey {
            body,
            band,
            hollows: false,
        },
        height: plane,
        pixels: 0,
        samples: Vec::new(),
        has_film: false,
    });
    index
}

#[cfg(test)]
mod tests {
    use super::*;
    use thrum_water_model::{Bed, Body, BodyKind, Chart, Profile, Stage};

    #[test]
    fn slope_votes_only_where_the_map_is_wet() {
        let footprint: Vec<bool> = (0..81)
            .map(|i| (1..8).contains(&(i % 9)) && (1..8).contains(&(i / 9)))
            .collect();
        let bed = Bed::new(
            [0.0; 2],
            2.0,
            [9; 2],
            footprint
                .iter()
                .map(|wet| if *wet { -1.0 } else { 6.0 })
                .collect(),
        )
        .expect("contained");
        let chart = Chart {
            footprint,
            levels: (0..81).map(|i| 2.0 + f64::from(i % 9) * 0.25).collect(),
            currents: vec![[0.0; 2]; 81],
            ends: vec![],
        };
        let map = Map::prepare(
            bed,
            vec![Body {
                name: "graded".into(),
                kind: BodyKind::Chart(chart),
                level: 0.0,
                stage: Stage {
                    min: 0.0,
                    max: 0.0,
                    value: 0.0,
                },
                fetch: 1.0,
                gains: [0.0; 4],
            }],
            Profile {
                margin_height: 0.0,
                swash_ratio: 0.0,
            },
        )
        .expect("river");
        let charts = [map.surface_bounds(0)];
        let eye = DVec3::new(1.0, 4.0, 8.0);
        let point = DVec3::new(8.0, 3.0, 8.0);
        let ray = (point - eye) / 10.0;
        let (body, t, height) = hit(&map, &charts, eye, ray, 100.0).expect("graded hit");
        assert!((height - 3.0).abs() < 0.01 && (t - 10.0).abs() < 0.01);
        assert!(hit(&map, &charts, eye, ray, 5.0).is_none());
        assert!(hit(&map, &charts, eye - DVec3::Z * 8.0, ray, 100.0).is_none());
        let mut levels = Vec::new();
        let first = band(&mut levels, body, height, eye.y);
        assert_eq!(first, band(&mut levels, body, height + 0.1, eye.y));
        assert_ne!(first, band(&mut levels, body, height - 1.0, eye.y));
    }
}
