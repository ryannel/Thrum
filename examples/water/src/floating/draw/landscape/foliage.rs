//! One bend per nearby plant, shared by every view. Tall crowns and reed
//! blades use the same small-angle curve in their own local units.
use super::{ShorePose, sedge};
use glam::Vec2;
use std::sync::{Arc, Mutex};
use thrum_render::contribution::ContributionFrame;
use thrum_water_model::Map;

pub(super) const MOVING: u32 = 8;
pub(super) const PINE: u32 = 16;
pub(super) const MAX_PINE_BEND: f32 = 0.0065;

pub(super) struct Flow {
    pub map: Option<Arc<Mutex<Map>>>,
    pub wind: Vec2,
    pub live: Option<Arc<Mutex<Option<thrum_water::LiveForcing>>>>,
}

impl Flow {
    fn wind_at(&self, frame: &ContributionFrame, seconds: f64) -> Option<Vec2> {
        let field = self.live.as_ref()?.lock().expect("wind publication");
        let time = frame.time;
        let sample = field.as_ref()?.at(time.epoch, time.timeline, seconds)?;
        let wind = sample.wind_at(seconds).ok()?;
        Some(glam::DVec2::from_array(wind).as_vec2())
    }
}

// Broad gusts pass through the stand. Apply the load of the local
// breeze in display seconds even in a time-lapse of the sky.
fn pine(at: Vec2, seconds: f32, wind: Vec2) -> Vec2 {
    let heading = wind.normalize_or_zero();
    let along = at.dot(heading);
    let cross = at.perp_dot(heading);
    let sweep = (1.74 * seconds - 0.28 * along + 0.12 * cross).sin();
    let flick = (3.53 * seconds - 0.54 * along - 0.74 * cross).sin();
    let turn = (2.25 * seconds - 0.37 * along + 0.43 * cross).sin();
    let response = wind.length_squared() / (wind.length_squared() + 31.);
    let load = heading * (0.68 + 0.38 * sweep + 0.23 * flick) + heading.perp() * (0.26 * turn);
    (load * response).clamp_length_max(1.) * MAX_PINE_BEND
}

pub(super) struct Motion(Vec<[u32; 2]>);

impl Motion {
    pub(super) fn new(records: &[ShorePose]) -> Self {
        let count = records[1..].partition_point(|p| p.valid & MOVING != 0);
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
        if self.is_empty() {
            return;
        }
        let display = thrum_sea::display_seconds(frame.time);
        let wind = flow.wind_at(frame, display).unwrap_or(flow.wind);
        let map = flow.map.as_ref().map(|map| map.lock().expect("river"));
        let seconds = display as f32;
        for (pose, previous) in records[1..].iter_mut().zip(&self.0) {
            let p = &mut pose.words;
            let at = Vec2::new(f32::from_bits(p[0]), f32::from_bits(p[2]));
            let now = if pose.valid & PINE != 0 {
                pine(at, seconds, wind)
            } else {
                sedge::clump(
                    map.as_deref().expect("reeds have a river"),
                    at,
                    seconds,
                    f32::from_bits(p[3]),
                    wind,
                )
            }
            .to_array()
            .map(f32::to_bits);
            p[8..10].copy_from_slice(&now);
            p[10..12].copy_from_slice(if frame.history_reset { &now } else { previous });
        }
    }

    /// How far the bend of any plant of `range` differs from the last submitted picture's.
    pub(super) fn turned(&self, records: &[ShorePose], range: std::ops::Range<u32>) -> f32 {
        let range = range.start as usize - 1..range.end as usize - 1;
        let bend = |words: &[u32]| Vec2::new(f32::from_bits(words[0]), f32::from_bits(words[1]));
        self.0[range.clone()]
            .iter()
            .zip(&records[1..][range])
            .map(|(before, pose)| bend(before).distance(bend(&pose.words[8..10])))
            .fold(0.0, f32::max)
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
    fn crowns_sway_with_the_local_wind_and_keep_only_submitted_bends() {
        let wind = Vec2::new(-7., -1.);
        let at = Vec2::new(0.9, 0.4);
        let mut range = [f32::INFINITY, 0.];
        for i in 0..480_i16 {
            let t = f32::from(i) / 60.;
            assert_eq!(pine(at, t, Vec2::ZERO), Vec2::ZERO);
            let bend = pine(at, t, wind);
            assert!(bend.dot(wind) > 0.);
            let next = pine(at, t + 1. / 60., wind);
            let reach = 32. * bend.length();
            range[0] = range[0].min(reach);
            range[1] = range[1].max(reach);
            assert!(32. * bend.distance(next) < 0.01);
            assert!(pine(at, t, wind * 12.).length() <= MAX_PINE_BEND + 1e-6);
        }
        assert!(range[1] - range[0] > 0.07);
        let bank = ShorePose {
            words: [0; 32],
            valid: 1,
        };
        let mut records = [bank; 4];
        records[1].valid |= 4 | MOVING;
        records[2].valid |= 4 | MOVING | PINE;
        records[3].valid |= 4;
        let mut motion = Motion::new(&records);
        let mut previous = Vec::new();
        for (pose, bend) in records[1..3]
            .iter_mut()
            .zip([Vec2::Y * 0.2, pine(at, 0., wind)])
        {
            let values = bend.to_array().map(f32::to_bits);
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
