use std::fmt;

/// Why the parts of a net do not make one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NetError {
    /// It has no points, or more than [`crate::Net::MOST_POINTS`].
    Points(usize),
    /// It has more limbs than [`crate::Net::MOST_LIMBS`].
    Limbs(usize),
    /// A length, a leash, a face or a held point names a point that is not there.
    UnknownPoint(u32),
    /// The table of room does not have a number for each limb and point.
    Room {
        /// Numbers it should have.
        wanted: usize,
        /// Numbers it has.
        given: usize,
    },
    /// A place, a length or an amount of room is not finite, or a length is not over zero.
    Number,
}

impl fmt::Display for NetError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Points(count) => write!(
                f,
                "a net has between 1 and {} points, not {count}",
                crate::Net::MOST_POINTS
            ),
            Self::Limbs(count) => write!(
                f,
                "a net keeps out of at most {} limbs, not {count}",
                crate::Net::MOST_LIMBS
            ),
            Self::UnknownPoint(point) => write!(f, "the net has no point {point}"),
            Self::Room { wanted, given } => write!(
                f,
                "a net needs its room beside each limb at each point: {wanted} numbers, not {given}"
            ),
            Self::Number => f.write_str("a net has a number that is no place or length"),
        }
    }
}

impl std::error::Error for NetError {}
