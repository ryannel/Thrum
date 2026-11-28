use super::{Number as N, Vector};

/// Rotate an xy vector anticlockwise by a normalized turn in `[0, 1)`.
///
/// Quadrant reduction preserves exact quarter turns. Within each quadrant,
/// the sine and cosine use explicitly rounded binary32 operations.
pub fn rotate_vector(turn: N, point: Vector) -> Vector {
    let quarters = turn * N::from_i32(4);
    let quadrant = quarters.to_i32();
    let remainder = quarters - N::from_i32(quadrant);
    let Vector { x, y } = if remainder == N::ZERO {
        point
    } else {
        let (sin, cos) = quarter_sin_cos(remainder);
        Vector {
            x: cos * point.x - sin * point.y,
            y: sin * point.x + cos * point.y,
        }
    };
    let negate = |n: N| if n == N::ZERO { N::ZERO } else { -n };
    match quadrant {
        1 => Vector { x: negate(y), y: x },
        2 => Vector {
            x: negate(x),
            y: negate(y),
        },
        3 => Vector { x: y, y: negate(x) },
        _ => Vector { x, y },
    }
}

fn quarter_sin_cos(fraction: N) -> (N, N) {
    // Taylor's polynomial on [0, pi/2], evaluated in the portable numbers.
    let radians = fraction * N::literal(std::f32::consts::FRAC_PI_2);
    let square = radians * radians;
    let sine = radians
        * (N::ONE
            - square / N::from_i32(6)
                * (N::ONE
                    - square / N::from_i32(20)
                        * (N::ONE
                            - square / N::from_i32(42)
                                * (N::ONE
                                    - square / N::from_i32(72)
                                        * (N::ONE - square / N::from_i32(110))))));
    let cosine = N::ONE
        - square / N::from_i32(2)
            * (N::ONE
                - square / N::from_i32(12)
                    * (N::ONE
                        - square / N::from_i32(30)
                            * (N::ONE
                                - square / N::from_i32(56)
                                    * (N::ONE
                                        - square / N::from_i32(90)
                                            * (N::ONE - square / N::from_i32(132))))));
    (sine, cosine)
}

/// Wrap a portable number of turns into the half-open full turn.
pub fn normalize_turn(turn: N) -> N {
    let wrapped = turn - turn.floor();
    if wrapped == N::ONE || wrapped == N::ZERO {
        N::ZERO
    } else {
        wrapped
    }
}

/// Return the normalized turn of an xy direction, using only profile numbers.
/// The zero vector points along positive x.
pub fn direction_turn(direction: Vector) -> N {
    let x = direction.x.abs();
    let y = direction.y.abs();
    if (x == N::ZERO) && (y == N::ZERO) {
        return N::ZERO;
    }
    let octant = |ratio: N| {
        // Range reduction keeps the argument of the arctangent series below 0.42.
        const OCTANT: N = N::literal(0.125);
        const REDUCE_AT: N = N::literal(0.414_213_57);
        const INV_TAU: N = N::literal(0.159_154_94);
        let (base, argument) = if ratio > REDUCE_AT {
            (OCTANT, (ratio - N::ONE) / (ratio + N::ONE))
        } else {
            (N::ZERO, ratio)
        };
        let square = argument * argument;
        let mut series = N::ZERO;
        for term in [15, 13, 11, 9, 7, 5, 3, 1] {
            series = N::ONE / N::from_i32(term) - square * series;
        }
        base + argument * series * INV_TAU
    };
    let quadrant = if y <= x {
        octant(y / x)
    } else {
        N::literal(0.25) - octant(x / y)
    };
    let half = if direction.x < N::ZERO {
        N::literal(0.5) - quadrant
    } else {
        quadrant
    };
    normalize_turn(if direction.y < N::ZERO { -half } else { half })
}

/// Rotate the horizontal components of a vector about positive y.
pub fn rotate_horizontal(turn: N, point: Vector) -> Vector {
    let result = rotate_vector(
        turn,
        Vector {
            x: point.x,
            y: -point.y,
        },
    );
    Vector {
        x: result.x,
        y: -result.y,
    }
}

/// Canonical words for literal rounding, turn directions, and planar and
/// horizontal rotation across the SDK's supported targets.
pub fn rotation_vectors() -> Vec<u32> {
    let mut words = Vec::new();
    for degrees in [
        -721.0, -143.0, -90.0, 0.0, 9.0, 37.0, 90.0, 179.0, 270.0, 720.0,
    ] {
        let turn = normalize_turn(N::literal(degrees) / N::from_i32(360));
        let direction = rotate_vector(
            turn,
            Vector {
                x: N::ONE,
                y: N::ZERO,
            },
        );
        let point = Vector {
            x: N::literal(1.5),
            y: N::literal(-2.5),
        };
        let planar = rotate_vector(turn, point);
        let horizontal = rotate_horizontal(turn, point);
        let product = normalize_turn(turn + normalize_turn(N::literal(0.125)));
        let rotated = rotate_horizontal(
            product,
            Vector {
                x: N::ZERO,
                y: -N::ONE,
            },
        );
        words.extend(
            [
                turn,
                direction.x,
                direction.y,
                planar.x,
                planar.y,
                horizontal.x,
                horizontal.y,
                product,
                rotated.x,
                rotated.y,
            ]
            .map(N::to_bits),
        );
    }
    words.extend([N::literal(16_777_216.0), N::from_i32(16_777_217)].map(N::to_bits));
    words
}
