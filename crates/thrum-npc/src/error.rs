use std::fmt;

/// Why a kernel refused its input. The refused pass leaves its earlier answers in place.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum NpcError {
    /// A group's radius is negative or not finite.
    GroupRadius,
    /// A member's place is outside the level's query domain or not finite.
    Member(thrum_sim3d::QueryError),
    /// A member's place in a 2D level is not finite.
    Member2d(thrum_sim2d::QueryError),
    /// A limit is negative or not finite.
    Limits,
}

impl fmt::Display for NpcError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::GroupRadius => f.write_str("a group's radius must be finite and not negative"),
            Self::Member(error) => {
                write!(f, "a member's 3D neighbour query was refused: {error:?}")
            }
            Self::Member2d(error) => {
                write!(f, "a member's 2D neighbour query was refused: {error:?}")
            }
            Self::Limits => f.write_str("steering limits must be finite and not negative"),
        }
    }
}

impl std::error::Error for NpcError {}
