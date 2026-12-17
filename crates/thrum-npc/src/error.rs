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
    /// A limit is negative or not finite, or the paces' speeds do not rise with their ranks.
    Limits,
    /// An avoidance setting or request is invalid, or the requests do not match the gather.
    Avoidance,
    /// A smart object is placed twice, has too many spots, or a place or facing is invalid.
    Spots,
    /// A think cadence of zero ticks.
    Choice,
    /// A sense declaration has an invalid range, cone cosine, or noise radius.
    Senses,
    /// A tier configuration, itinerary, or day clock has invalid radii, intervals, speeds, or no enabled tier.
    Tiers,
    /// A wait or dormant limit names a moment of the day clock, but no day clock was provided.
    MissingDayClock,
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
            Self::Limits => f.write_str(
                "steering limits must be finite and not negative, with speeds rising with pace",
            ),
            Self::Avoidance => f.write_str(
                "avoidance settings must be finite, with horizons of at least one tick, and its \
                 requests must match the neighbour gather",
            ),
            Self::Spots => f.write_str(
                "a smart object is placed once, with at most 256 spots and finite places and a \
                 horizontal facing",
            ),
            Self::Choice => f.write_str("a think cadence must be at least one tick"),
            Self::Senses => f.write_str(
                "sense ranges and noise radii must be finite and not negative, and a sight \
                 half-angle cosine must lie between -1 and 1",
            ),
            Self::Tiers => f.write_str(
                "tier radii must be finite, non-negative and rising, intervals and speeds must be \
                 positive, cell size must be positive, and at least one tier must be enabled",
            ),
            Self::MissingDayClock => f.write_str(
                "a wait or dormant limit until a moment of the day clock requires a day clock",
            ),
        }
    }
}

impl std::error::Error for NpcError {}
