//! One current sample and one bend per clump, shared by every view.
use super::ShorePose;
use glam::Vec2;
use std::sync::{Arc, Mutex};
use thrum_render::contribution::ContributionFrame;
use thrum_water_model::Map;

pub(super) const MAX_BEND: f32 = 0.62;
pub(super) const SEDGE: u32 = 8;

pub(super) struct Flow {
    pub map: Arc<Mutex<Map>>,
    pub wind: Vec2,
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

pub(super) struct Motion(Vec<[u32; 2]>);

impl Motion {
    pub(super) fn new(records: &[ShorePose]) -> Self {
        let count = records[1..].partition_point(|p| p.valid & SEDGE != 0);
        Self(vec![[0; 2]; count])
    }

    pub(super) fn len(&self) -> usize {
        self.0.len()
    }

    pub(super) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    #[expect(
        clippy::cast_possible_truncation,
        reason = "metre-scale display motion"
    )]
    pub(super) fn record(&self, flow: &Flow, frame: &ContributionFrame, records: &mut [ShorePose]) {
        let map = flow.map.lock().expect("river");
        let seconds = thrum_sea::display_seconds(frame.time) as f32;
        for (pose, previous) in records[1..].iter_mut().zip(&self.0) {
            let p = &mut pose.words;
            let at = Vec2::new(f32::from_bits(p[0]), f32::from_bits(p[2]));
            let size = f32::from_bits(p[3]);
            let (current, wet) =
                map.wet_sample(at.as_dvec2().to_array())
                    .map_or((Vec2::ZERO, 0.), |sample| {
                        let [x, z] = sample.row.current;
                        (
                            Vec2::new(x as f32, z as f32),
                            (sample.depth as f32 / size).min(1.),
                        )
                    });
            let now = bend(at, seconds, flow.wind, current, wet)
                .to_array()
                .map(f32::to_bits);
            p[8..10].copy_from_slice(&now);
            p[10..12].copy_from_slice(if frame.history_reset { &now } else { previous });
        }
    }

    pub(super) fn commit(&mut self, records: &[ShorePose]) {
        for (previous, pose) in self.0.iter_mut().zip(&records[1..]) {
            previous.copy_from_slice(&pose.words[8..10]);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn river_sedge_follows_the_wet_part_and_keeps_only_submitted_bends() {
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

        let bank = ShorePose {
            words: [0; 32],
            valid: 1,
        };
        let mut records = [bank; 4];
        records[1].valid |= 4 | SEDGE;
        records[2].valid |= 4 | SEDGE;
        records[3].valid |= 4;
        let mut motion = Motion::new(&records);
        let mut previous = Vec::new();
        for (pose, point) in records[1..3].iter_mut().zip([at, at + Vec2::X]) {
            let values = bend(point, 0., wind, water, 1.)
                .to_array()
                .map(f32::to_bits);
            previous.push(values);
            pose.words[8..10].copy_from_slice(&values);
        }
        motion.commit(&records);
        records[1].words[8..10].fill(0);
        assert_eq!(motion.0, previous);
        assert_ne!(motion.0[0], motion.0[1]);
        motion.commit(&records);
        assert_eq!(motion.0, [[0; 2], previous[1]]);
    }
}
