use crate::Transform2d;

/// A 2D transform at the fraction used to draw the picture.
///
/// ```
/// fn position(pose: &thrum::Pose2d) -> [f32; 2] { pose.position }
/// ```
#[derive(Clone, Copy, Debug, Default)]
pub struct Pose2d {
    /// World position in drawing units.
    pub position: [f32; 2],
    /// Counterclockwise rotation in radians.
    pub turn: f32,
    /// Uniform scale.
    pub scale: f32,
    /// The newer pose was reached by a cut.
    pub cut: bool,
}

impl Pose2d {
    pub(crate) fn sample(
        at: Transform2d,
        previous: Option<Transform2d>,
        alpha: f32,
        cut: bool,
        first_for_page: bool,
    ) -> Self {
        let position = |at: Transform2d| [at.position.x.float(), at.position.y.float()];
        let radians = |at: Transform2d| {
            let direction = at.turn.direction();
            direction.y.float().atan2(direction.x.float())
        };
        let previous = previous.filter(|_| !cut).unwrap_or(at);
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
            cut: cut && first_for_page,
        }
    }
}
