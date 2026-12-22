//! A reed responds to water and air in proportion to its immersion.
use glam::Vec2;
use thrum_water_model::Map;

pub(super) const MAX_BEND: f32 = 0.62;

#[expect(
    clippy::cast_possible_truncation,
    reason = "bounded speed and depth of one clump"
)]
pub(super) fn clump(map: &Map, at: Vec2, seconds: f32, size: f32, wind: Vec2) -> Vec2 {
    let (current, wet) =
        map.wet_sample(at.as_dvec2().to_array())
            .map_or((Vec2::ZERO, 0.), |sample| {
                let [x, z] = sample.row.current;
                (
                    Vec2::new(x as f32, z as f32),
                    (sample.depth as f32 / size).min(1.),
                )
            });
    bend(at, seconds, wind, current, wet)
}

// The exposed portion feels the breeze. Submerged leaves stream with
// the chart current, with a little cross-stream flutter. The clump's
// position sets its phase so a patch moves together without lockstep.
fn bend(at: Vec2, seconds: f32, wind: Vec2, current: Vec2, wet: f32) -> Vec2 {
    let ripple = (4.6 * seconds - 3.2 * at.y + 1.8 * at.x).sin();
    let gust = (2.1 * seconds + 1.7 * at.x + 0.6 * at.y).sin();
    let flutter = (7.4 * seconds + 5.3 * at.x - 6.7 * at.y).sin();
    let air = wind * (0.024 + 0.012 * gust + 0.006 * ripple);
    let stream = current / (0.47 + current.length());
    let drag = stream * (0.68 + 0.13 * ripple + 0.09 * gust)
        + stream.perp() * (0.14 * flutter + 0.10 * ripple);
    air.lerp(drag, wet).clamp_length_max(MAX_BEND)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn river_sedge_follows_the_wet_part() {
        let wind = -Vec2::X * 3.;
        // Check the wet fraction below the bend limit. Strong currents
        // saturate the fully submerged response before the partial one.
        let water = Vec2::Y * 0.6;
        let at = Vec2::new(0.9, 0.4);
        let dry = bend(at, 0., wind, water, 0.);
        assert!(dry.x < 0. && dry.y.abs() < f32::EPSILON);
        let wet = bend(at, 0., wind, water, 1.);
        assert!(wet.y > 0. && wet.distance(bend(at, 0.4, wind, water, 1.)) > 0.01);
        assert!(bend(at, 0., wind, water, 0.5).distance(dry.lerp(wet, 0.5)) < 1e-5);
        for i in 0..180_i16 {
            let t = f32::from(i) / 60.;
            let flood = Vec2::Y * 6.;
            let next = bend(at, t, wind, flood, 1.);
            assert!(next.y > 0. && next.length() <= MAX_BEND + 1e-6);
            assert!(next.distance(bend(at, t + 1. / 60., wind, flood, 1.)) < 0.05);
        }
    }
}
