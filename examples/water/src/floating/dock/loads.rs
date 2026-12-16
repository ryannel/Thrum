//! Pressure returned by the moored hull. Sliding an entire uniform
//! patch to follow the centre of pressure excites a short wave at each
//! edge on every change in trim. Instead, project the solved loads
//! onto fixed sections. The projection preserves both first moments.
use super::{EMPTY_KG, GRAVITY, SIDE, Snapshot, ends};
use thrum_water::interaction::Waterplane;

#[derive(Default, Clone, Copy)]
pub(super) struct Reaction {
    pub(super) force: f64,
    pub(super) ends: [f64; 2],
    pub(super) moments: [f64; 2],
}

impl Reaction {
    pub(super) fn rest() -> Self {
        Self {
            force: EMPTY_KG * GRAVITY,
            ..Self::default()
        }
    }

    pub(super) fn pressures(self, pose: Snapshot) -> [Waterplane; 6] {
        let cover = (pose.sea - pose.bottom - SIDE).max(0.0);
        // The triangular edge has variance spread²/6. As the boat goes
        // under, soften the waterplane by one additional depth RMS.
        let spread = 0.25_f64.hypot(6.0_f64.sqrt() * cover);
        let mut area = 0.0;
        let mut first = 0.0;
        for column in ends::columns().into_iter().take(ends::COLUMNS / 2) {
            area += column.area;
            first += column.place[0].abs() * column.area;
        }
        let arm = first / area;
        let half = [0.8, 0.4];
        let main = self.force - self.ends[0] - self.ends[1];
        // End plates carry the integrated force at their area centroids.
        // Transfer residual torques to four quarter plates on the hold.
        let pitch = (self.moments[0] - arm * (self.ends[1] - self.ends[0])) / half[0];
        let roll = self.moments[1] / half[1];
        [
            (-1., -1., 1),
            (-1., 1., 2),
            (1., -1., 3),
            (1., 1., 4),
            (-1., 0., 5),
            (1., 0., 6),
        ]
        .map(|(x, z, id)| {
            let (place, half_extent, force) = if id <= 4 {
                (
                    [x * half[0], z * half[1]],
                    half,
                    0.25 * (main + x * pitch + z * roll),
                )
            } else {
                (
                    [x * arm, 0.],
                    [ends::LENGTH * 0.5, area / (2. * ends::LENGTH)],
                    self.ends[usize::from(id == 6)],
                )
            };
            Waterplane {
                id,
                place,
                heading: 0.,
                half_extent,
                spread,
                force,
            }
        })
    }
}
