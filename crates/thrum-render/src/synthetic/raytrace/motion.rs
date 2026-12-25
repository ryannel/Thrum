//! How a thing that rays meet moves from picture to picture, as its flags tell the shaders.

/// The lowest eight bits hold how many centimetres the thing as a whole goes, so one that turns in its
/// place goes nowhere. Above them stands whether any part of it moves at all. The default stands still.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct RayMotion(u32);

/// `RAY_STIRS` in batch_records.wgsl.
const STIRS: u32 = 1 << 8;
/// `RAY_MOTION_SHIFT` in hit_radiance.wgsl.
const IN_FLAGS: u32 = 16;
/// Less than this many metres, or radians, is nothing.
const STILL: f32 = 1e-3;

impl RayMotion {
    /// From one row-major affine transform to the next.
    pub(crate) fn between(before: &[f32; 12], now: &[f32; 12]) -> Self {
        let by: [f32; 12] = std::array::from_fn(|at| now[at] - before[at]);
        if by.iter().all(|by| by.abs() < STILL) {
            return Self::default();
        }
        let gone = glam::Vec3::new(by[3], by[7], by[11]).length() * 100.0;
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "a length that is held to what eight bits hold"
        )]
        let centimetres = gone.min(255.0) as u32;
        Self(STIRS | centimetres)
    }

    /// The bits it takes among a thing's flags.
    pub(super) const MASK: u32 = 0xffff << IN_FLAGS;

    pub(super) fn flags(self) -> u32 {
        self.0 << IN_FLAGS
    }
}

#[cfg(test)]
mod tests {
    use super::{RayMotion, STIRS};
    use glam::{Mat4, Vec3};

    #[test]
    fn a_door_stirs_and_a_car_goes() {
        let rows = |placed: Mat4| std::array::from_fn(|at| placed.row(at / 4)[at % 4]);
        let motion = |by: Mat4| {
            let stands = Mat4::from_translation(Vec3::new(40.0, 0.0, -9.0));
            RayMotion::between(&rows(stands), &rows(stands * by)).0
        };
        assert_eq!(motion(Mat4::IDENTITY), 0);
        assert_eq!(motion(Mat4::from_rotation_y(0.03)), STIRS);
        let car = Mat4::from_translation(Vec3::X * 0.467);
        assert_eq!(motion(car), STIRS + 46);
        let shot = Mat4::from_translation(Vec3::X * 30.0);
        assert_eq!(motion(shot), STIRS + 255);
    }
}
