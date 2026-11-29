// Use the rounding residual when a geometric predicate loses its leading bits.
// All components, including the residuals, use the rules profile's Number.
use thrum_core::profile::Number;

use crate::{Vector3, n};

mod affine;

pub(crate) use self::affine::within as affine_within;

pub(crate) fn sum<const N: usize>(values: [Number; N]) -> Number {
    sum_terms(&values, &mut [Number::ZERO; N])
}

fn sum_terms(values: &[Number], partials: &mut [Number]) -> Number {
    accumulate(values, partials)
        .iter()
        .fold(Number::ZERO, |total, part| total + *part)
}

fn accumulate<'a>(values: &[Number], partials: &'a mut [Number]) -> &'a [Number] {
    let mut count = 0;
    for &value in values {
        if value == Number::ZERO {
            continue;
        }
        let mut high = value;
        let mut next = 0;
        for index in 0..count {
            let (rounded, residual) = two_sum(high, partials[index]);
            if residual != Number::ZERO {
                partials[next] = residual;
                next += 1;
            }
            high = rounded;
        }
        partials[next] = high;
        count = next + 1;
    }
    &partials[..count]
}

fn sum_parts(values: &[Number], partials: &mut [Number]) -> (Number, Number) {
    let Some((&head, tail)) = accumulate(values, partials).split_last() else {
        return (Number::ZERO, Number::ZERO);
    };
    two_sum(
        head,
        tail.iter().fold(Number::ZERO, |total, part| total + *part),
    )
}

pub(crate) fn two_sum(a: Number, b: Number) -> (Number, Number) {
    let rounded = a + b;
    let recovered_b = rounded - a;
    let residual = (a - (rounded - recovered_b)) + (b - recovered_b);
    (rounded, residual)
}

/// Dot product of a sum of vectors, preserving cancellations between terms.
pub(crate) fn dot_sum<const N: usize>(axis: Vector3, vectors: [Vector3; N]) -> Number {
    let terms = dot_terms(axis, vectors);
    sum_terms(
        terms.as_flattened(),
        [[Number::ZERO; 6]; N].as_flattened_mut(),
    )
}

/// A projection's rounded value and its low word for comparing slab limits.
pub(crate) fn dot_sum_parts<const N: usize>(axis: Vector3, vectors: [Vector3; N]) -> [Number; 2] {
    let terms = dot_terms(axis, vectors);
    let (head, tail) = sum_parts(
        terms.as_flattened(),
        [[Number::ZERO; 6]; N].as_flattened_mut(),
    );
    [head, tail]
}

fn dot_terms<const N: usize>(axis: Vector3, vectors: [Vector3; N]) -> [[Number; 6]; N] {
    vectors.map(|vector| {
        let (x, x_tail) = product(axis.x, vector.x);
        let (y, y_tail) = product(axis.y, vector.y);
        let (z, z_tail) = product(axis.z, vector.z);
        [x, y, z, x_tail, y_tail, z_tail]
    })
}

/// Difference of products with both factors given as a leading word and a tail.
pub(crate) fn product_difference(
    a: [Number; 2],
    b: [Number; 2],
    c: [Number; 2],
    d: [Number; 2],
) -> Number {
    let expand = |left: [Number; 2], right: [Number; 2]| {
        left.map(|word| {
            right.map(|other| {
                let (head, tail) = product(word, other);
                [head, tail]
            })
        })
    };
    let terms = [expand(a, b), expand(c.map(|word| -word), d)];
    sum_terms(
        terms.as_flattened().as_flattened().as_flattened(),
        &mut [Number::ZERO; 16],
    )
}

/// Sign of squared distance minus the squared radius, keeping differences
/// too small to affect either rounded length. Inputs share a local frame.
pub(crate) fn squared_gap(first: Vector3, second: Vector3, radius: Number) -> Number {
    squared_gap_with_terms(first, second, radius, [Number::ZERO; 2])
}

/// Sign of the squared gap plus terms expressed in the same squared units.
pub(crate) fn squared_gap_with_terms(
    first: Vector3,
    second: Vector3,
    mut radius: Number,
    mut extra: [Number; 2],
) -> Number {
    let mut offsets = [
        (first.x, second.x),
        (first.y, second.y),
        (first.z, second.z),
    ]
    .map(|(a, b)| two_sum(a, -b));
    let mut maximum = (first - second).max_component().max(radius);
    // Scale before squaring tiny coordinates. Scale the terms directly so
    // an accumulated multiplier cannot overflow.
    let factor = n(1 << 16);
    while maximum > Number::ZERO && maximum < Number::ONE {
        for (head, tail) in &mut offsets {
            *head = *head * factor;
            *tail = *tail * factor;
        }
        radius = radius * factor;
        extra = extra.map(|term| term * factor * factor);
        maximum = maximum * factor;
    }
    let mut terms = [Number::ZERO; 22];
    for (index, (head, tail)) in offsets.into_iter().enumerate() {
        terms[index * 6..index * 6 + 6].copy_from_slice(&square_terms(head, tail));
    }
    let (squared, remainder) = product(radius, radius);
    terms[18..].copy_from_slice(&[-squared, -remainder, extra[0], extra[1]]);
    sum(terms)
}

fn square_terms(head: Number, tail: Number) -> [Number; 6] {
    let (squared, remainder) = product(head, head);
    let (mixed, mixed_tail) = product(head + head, tail);
    let (small, small_tail) = product(tail, tail);
    [squared, remainder, mixed, mixed_tail, small, small_tail]
}

/// Compare the distance to a cylinder's axis with its radius in the
/// unnormalised cross-section. Squaring after dividing by the edge length
/// can move a point exactly on a turned cylinder's wall off the surface.
pub(crate) fn cylinder_gap(offset: Vector3, edge: Vector3, radius: Number) -> Number {
    let mut terms = [Number::ZERO; 36];
    for (index, (a, b, c, d, component)) in [
        (offset.y, edge.z, offset.z, edge.y, edge.x),
        (offset.z, edge.x, offset.x, edge.z, edge.y),
        (offset.x, edge.y, offset.y, edge.x, edge.z),
    ]
    .into_iter()
    .enumerate()
    {
        let (left, left_tail) = product(a, b);
        let (right, right_tail) = product(c, d);
        let (head, rounding) = two_sum(left, -right);
        let tail = sum([rounding, left_tail, -right_tail]);
        let (edge_radius, edge_tail) = product(component, radius);
        terms[index * 12..index * 12 + 6].copy_from_slice(&square_terms(head, tail));
        terms[index * 12 + 6..index * 12 + 12]
            .copy_from_slice(&square_terms(edge_radius, edge_tail).map(|term| -term));
    }
    sum(terms)
}

fn split(value: Number) -> (Number, Number) {
    // Binary32 has 24 significand bits. Separate them without changing the value.
    let scaled = n(4097) * value;
    let high = scaled - (scaled - value);
    (high, value - high)
}

fn product(a: Number, b: Number) -> (Number, Number) {
    let rounded = a * b;
    if a == Number::ZERO || b == Number::ZERO {
        return (rounded, Number::ZERO);
    }
    let (ah, al) = split(a);
    let (bh, bl) = split(b);
    let residual = al * bl - (((rounded - ah * bh) - al * bh) - ah * bl);
    (rounded, residual)
}

fn difference_of_products(a: Number, b: Number, c: Number, d: Number) -> Number {
    let left = a * b;
    let right = c * d;
    let delta = left - right;
    if left == Number::ZERO
        || right == Number::ZERO
        || delta.abs() > left.abs().max(right.abs()) / n(1 << 22)
    {
        return delta;
    }
    let (_, left_tail) = product(a, b);
    let (_, right_tail) = product(c, d);
    sum([left, -right, left_tail, -right_tail])
}

pub(crate) fn cross(a: Vector3, b: Vector3) -> Vector3 {
    Vector3::new(
        difference_of_products(a.y, b.z, a.z, b.y),
        difference_of_products(a.z, b.x, a.x, b.z),
        difference_of_products(a.x, b.y, a.y, b.x),
    )
}

/// Cross product with subtraction and multiplication residuals carried into
/// the result. A cast uses the two words when its line is nearly axial.
pub(crate) fn cross_parts<const N: usize>(
    offsets: [Vector3; N],
    [edge, edge_tail]: [Vector3; 2],
) -> [Vector3; 2] {
    let component = |axis: usize| {
        let mut values = [[[Number::ZERO; 4]; 2]; N];
        for (row, offset) in values.iter_mut().zip(offsets) {
            for (terms, edge) in row.iter_mut().zip([edge, edge_tail]) {
                let (a, b, c, d) = match axis {
                    0 => (offset.y, edge.z, offset.z, edge.y),
                    1 => (offset.z, edge.x, offset.x, edge.z),
                    _ => (offset.x, edge.y, offset.y, edge.x),
                };
                let (left, left_tail) = product(a, b);
                let (right, right_tail) = product(c, d);
                *terms = [left, -right, left_tail, -right_tail];
            }
        }
        sum_parts(
            values.as_flattened().as_flattened(),
            [[[Number::ZERO; 4]; 2]; N]
                .as_flattened_mut()
                .as_flattened_mut(),
        )
    };
    let (x, x_tail) = component(0);
    let (y, y_tail) = component(1);
    let (z, z_tail) = component(2);
    [Vector3::new(x, y, z), Vector3::new(x_tail, y_tail, z_tail)]
}

pub(crate) fn dot_parts([a, a_tail]: [Vector3; 2], [b, b_tail]: [Vector3; 2]) -> Number {
    sum([dot_sum(a, [b, b_tail]), dot_sum(a_tail, [b, b_tail])])
}

pub(crate) fn scale_parts([head, tail]: [Vector3; 2], scale: Number) -> [Vector3; 2] {
    let component = |head, tail| {
        let (large, small) = product(head, scale);
        two_sum(large, sum([small, tail * scale]))
    };
    let (x, x_tail) = component(head.x, tail.x);
    let (y, y_tail) = component(head.y, tail.y);
    let (z, z_tail) = component(head.z, tail.z);
    [Vector3::new(x, y, z), Vector3::new(x_tail, y_tail, z_tail)]
}

/// Squared lengths are combined before rounding their small difference.
pub(crate) fn radial_gap(offset: [Vector3; 2], radius: [Vector3; 2], rate: [Vector3; 2]) -> Number {
    let (offset, offset_tail) = length_squared_parts(offset);
    let (radius, radius_tail) = length_squared_parts(radius);
    let (rate, rate_tail) = length_squared_parts(rate);
    let (limit, limit_tail) = product(radius, rate);
    sum([
        offset,
        offset_tail,
        -limit,
        -limit_tail,
        -(radius * rate_tail),
        -(radius_tail * rate),
        -(radius_tail * rate_tail),
    ])
}

fn length_squared_parts([head, tail]: [Vector3; 2]) -> (Number, Number) {
    let values = [
        square_terms(head.x, tail.x),
        square_terms(head.y, tail.y),
        square_terms(head.z, tail.z),
    ];
    sum_parts(values.as_flattened(), &mut [Number::ZERO; 18])
}

// Rescale a small direction by powers of two before multiplying. Direction
// and zero tests are invariant under this scaling, including parallel inputs.
pub(crate) fn conditioned(vector: Vector3) -> Vector3 {
    conditioned_parts([vector, Vector3::ZERO])[0]
}

pub(crate) fn conditioned_parts([mut head, mut tail]: [Vector3; 2]) -> [Vector3; 2] {
    let mut magnitude = head.max_component();
    let factor = n(1 << 16);
    while magnitude > Number::ZERO && magnitude < Number::ONE {
        head = head * factor;
        tail = tail * factor;
        magnitude = magnitude * factor;
    }
    [head, tail]
}

pub(crate) fn determinant(a: Vector3, b: Vector3, c: Vector3) -> Number {
    sum(determinant_terms(a, b, c))
}

/// Determinant of local vectors whose subtractions have retained their tails.
/// Accumulate all product terms together so cancellation between the tails
/// and the leading terms can resolve a zero or the sign of a small result.
pub(crate) fn determinant_sum<const N: usize>(
    [a, a_tail]: [Vector3; 2],
    [b, b_tail]: [Vector3; 2],
    weights: [Vector3; N],
) -> Number {
    if N == 1 && a_tail == Vector3::ZERO && b_tail == Vector3::ZERO {
        return determinant(a, b, weights[0]);
    }
    let mut terms = [[[[Number::ZERO; 24]; N]; 2]; 2];
    let mut partials = terms;
    let mut used = 0;
    let terms = terms.as_flattened_mut().as_flattened_mut();
    for left in [a, a_tail].into_iter().filter(|v| *v != Vector3::ZERO) {
        for right in [b, b_tail].into_iter().filter(|v| *v != Vector3::ZERO) {
            for weight in weights.into_iter().filter(|v| *v != Vector3::ZERO) {
                terms[used] = determinant_terms(left, right, weight);
                used += 1;
            }
        }
    }
    sum_terms(
        terms[..used].as_flattened(),
        partials
            .as_flattened_mut()
            .as_flattened_mut()
            .as_flattened_mut(),
    )
}

fn determinant_terms(a: Vector3, b: Vector3, c: Vector3) -> [Number; 24] {
    let mut terms = [Number::ZERO; 24];
    for (index, (left, right, weight)) in [
        (a.y, b.z, c.x),
        (a.z, b.x, c.y),
        (a.x, b.y, c.z),
        (a.z, b.y, -c.x),
        (a.x, b.z, -c.y),
        (a.y, b.x, -c.z),
    ]
    .into_iter()
    .enumerate()
    {
        let (high, low) = product(left, right);
        let (head, tail) = product(high, weight);
        let (small, remainder) = product(low, weight);
        terms[index * 4..index * 4 + 4].copy_from_slice(&[head, tail, small, remainder]);
    }
    terms
}
