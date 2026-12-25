use std::cmp::Ordering;

use thrum_core::profile::Number;

use crate::{Shape, SweepMode, Vector3, n, tree::compare};

pub(crate) fn center(shape: Shape) -> Vector3 {
    match shape {
        Shape::Sphere { center, .. }
        | Shape::Cuboid { center, .. }
        | Shape::Hull { center, .. } => center,
        Shape::Capsule { ends: [a, b], .. } => (a + b) / n(2),
        Shape::Triangle { corners: [a, b, c] } => (a + b + c) / n(3),
    }
}

/// Retain the requested hits without storing discarded later contacts.
pub(crate) struct Hits<'a, T, F> {
    out: &'a mut Vec<T>,
    earliest: Option<T>,
    mode: SweepMode,
    key: F,
}

impl<'a, T: Copy, K: Copy + Ord, F: Fn(T) -> (Number, K)> Hits<'a, T, F> {
    pub(crate) fn new(out: &'a mut Vec<T>, mode: SweepMode, key: F) -> Self {
        out.clear();
        Self {
            out,
            earliest: None,
            mode,
            key,
        }
    }

    pub(crate) fn push(&mut self, candidate: T) {
        if self.mode == SweepMode::All
            || (self.mode == SweepMode::FirstAlongPath && (self.key)(candidate).0 == Number::ZERO)
        {
            self.out.push(candidate);
        } else if self
            .earliest
            .is_none_or(|best| order((self.key)(candidate), (self.key)(best)).is_lt())
        {
            self.earliest = Some(candidate);
        }
    }

    pub(crate) fn finish(self) {
        self.out
            .sort_unstable_by(|&a, &b| order((self.key)(a), (self.key)(b)));
        self.out.extend(self.earliest);
    }
}

pub(crate) fn order<K: Copy + Ord>(a: (Number, K), b: (Number, K)) -> Ordering {
    compare(a.0, b.0).then(a.1.cmp(&b.1))
}
