use crate::{Transform2d, Transform3d};

/// A 2D transform at the fraction used to draw the picture.
///
/// ```
/// fn position(pose: &thrum::Pose2d) -> [f32; 2] { pose.position }
/// ```
#[derive(Clone, Copy, Debug, Default)]
pub struct Pose2d {
    /// World position in drawing units.
    ///
    /// ```
    /// fn point(pose: &thrum::Pose2d) -> [f32; 2] { pose.position }
    /// ```
    pub position: [f32; 2],
    /// Counterclockwise rotation in radians.
    ///
    /// ```
    /// fn bearing(pose: &thrum::Pose2d) -> f32 { pose.turn }
    /// ```
    pub turn: f32,
    /// Uniform scale.
    ///
    /// ```
    /// fn scale(pose: &thrum::Pose2d) -> f32 { pose.scale }
    /// ```
    pub scale: f32,
    /// True in the first picture of a pose reached by a cut.
    ///
    /// ```
    /// fn cut(pose: &thrum::Pose2d) -> bool { pose.cut }
    /// ```
    pub cut: bool,
}

impl Pose2d {
    pub(crate) fn sample(
        at: Transform2d,
        previous: Option<Transform2d>,
        alpha: f32,
        endpoint_cut: bool,
        cut: bool,
    ) -> Self {
        let position = |at: Transform2d| [at.position.x.float(), at.position.y.float()];
        let radians = |at: Transform2d| {
            let direction = at.turn.direction();
            direction.y.float().atan2(direction.x.float())
        };
        let previous = previous.filter(|_| !endpoint_cut).unwrap_or(at);
        let from = position(previous);
        let to = position(at);
        let from_turn = radians(previous);
        let turn_delta = radians(at) - from_turn;
        let shortest = (turn_delta + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU)
            - std::f32::consts::PI;
        Self {
            position: std::array::from_fn(|axis| from[axis] + alpha * (to[axis] - from[axis])),
            turn: from_turn + alpha * shortest,
            scale: previous.scale.float() + alpha * (at.scale.float() - previous.scale.float()),
            cut,
        }
    }
}

/// A 3D transform sampled at the fraction used to draw the picture.
///
/// ```
/// fn height(pose: &thrum::Pose3d) -> f32 { pose.position[1] }
/// ```
#[derive(Clone, Copy, Debug, Default)]
pub struct Pose3d {
    /// World position in drawing units.
    ///
    /// ```
    /// let _ = thrum::Pose3d::default().position;
    /// ```
    pub position: [f32; 3],
    /// Orientation at the sampled position.
    ///
    /// ```
    /// let _ = thrum::Pose3d::default().rotation.forward();
    /// ```
    pub rotation: crate::Rot3,
    /// Uniform scale.
    ///
    /// ```
    /// let _ = thrum::Pose3d::default().scale;
    /// ```
    pub scale: f32,
    /// Whether a discontinuity was shown in this picture.
    ///
    /// ```
    /// assert!(!thrum::Pose3d::default().cut);
    /// ```
    pub cut: bool,
}

impl Pose3d {
    pub(crate) fn sample(
        at: Transform3d,
        previous: Option<Transform3d>,
        alpha: f32,
        endpoint_cut: bool,
        cut: bool,
    ) -> Self {
        let from = previous.filter(|_| !endpoint_cut).unwrap_or(at);
        let position = |value: crate::Vec3| [value.x.float(), value.y.float(), value.z.float()];
        let from_position = position(from.position);
        let to_position = position(at.position);
        Self {
            position: std::array::from_fn(|axis| {
                from_position[axis] + alpha * (to_position[axis] - from_position[axis])
            }),
            rotation: from.rotation.interpolate(at.rotation, alpha),
            scale: from.scale.float() + alpha * (at.scale.float() - from.scale.float()),
            cut,
        }
    }
}
