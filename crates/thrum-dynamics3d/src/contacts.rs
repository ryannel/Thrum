//! A touching pair's contact, kept as world state.
use thrum_core::{
    StableId,
    profile::{Digest, Number as N, StateDecode, StateDecodeError, StateEncode, StateReader},
};

/// One contact point a pair keeps between ticks: which features touch and the impulses
/// the solver left on it, which warm-start the next tick's solve.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ContactPoint {
    /// Feature identity matching the point across ticks.
    pub feature: u32,
    /// Accumulated normal impulse carried into the next tick.
    pub normal_impulse: N,
    /// Accumulated tangent impulses along the pair's two tangent axes.
    pub tangent_impulse: [N; 2],
}

/// A pair of bodies close enough to touch within a tick.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ContactPair {
    /// The lesser stable identity.
    pub a: StableId,
    /// The greater stable identity.
    pub b: StableId,
    /// Whether the pair touched in the tick that left it.
    pub touching: bool,
    /// Number of active contact points, up to four.
    pub count: u8,
    /// Active points occupy `..usize::from(self.count)`.
    pub points: [ContactPoint; 4],
}

impl ContactPair {
    /// The active contact points for this pair.
    pub fn kept(&self) -> &[ContactPoint] {
        &self.points[..usize::from(self.count)]
    }

    /// Mutable view of the active contact points for this pair.
    pub fn kept_mut(&mut self) -> &mut [ContactPoint] {
        &mut self.points[..usize::from(self.count)]
    }
}

/// Every pair's contact, in the pairs' fixed order: by the two bodies' stable identities.
///
/// This is world state: the next tick's result depends on it. Keep it in the game's
/// authority resources so the world digest, the undo journal and a baseline cover it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Contacts {
    pub(crate) pairs: Vec<ContactPair>,
}

impl Contacts {
    /// No pairs.
    pub fn new() -> Self {
        Self::default()
    }

    /// Pairs held, touching or about to.
    pub fn len(&self) -> usize {
        self.pairs.len()
    }

    /// Whether no pair is held.
    pub fn is_empty(&self) -> bool {
        self.pairs.is_empty()
    }

    /// Pairs that touched in the last step.
    pub fn touching(&self) -> usize {
        self.pairs.iter().filter(|pair| pair.touching).count()
    }

    /// All retained pairs in identity order.
    pub fn pairs(&self) -> &[ContactPair] {
        &self.pairs
    }

    /// Mutable access to retained pairs, for inspection controls and perturbation tests.
    pub fn pairs_mut(&mut self) -> &mut [ContactPair] {
        &mut self.pairs
    }

    /// The stable identities of each touching pair, in the fixed order.
    pub fn touching_pairs(&self) -> impl Iterator<Item = (StableId, StableId)> + '_ {
        self.pairs
            .iter()
            .filter(|pair| pair.touching)
            .map(|pair| (pair.a, pair.b))
    }
}

impl StateEncode for Contacts {
    fn encode(&self, digest: &mut Digest<'_>) {
        u64::try_from(self.pairs.len())
            .expect("pair count fits")
            .encode(digest);
        for pair in &self.pairs {
            pair.a.0.encode(digest);
            pair.b.0.encode(digest);
            pair.touching.encode(digest);
            pair.count.encode(digest);
            for point in pair.kept() {
                point.feature.encode(digest);
                point.normal_impulse.encode(digest);
                point.tangent_impulse[0].encode(digest);
                point.tangent_impulse[1].encode(digest);
            }
        }
    }
}

impl StateDecode for Contacts {
    fn decode(reader: &mut StateReader<'_>) -> Result<Self, StateDecodeError> {
        let count = usize::try_from(u64::decode(reader)?).map_err(|_| StateDecodeError::Invalid)?;
        let mut pairs = Vec::with_capacity(count.min(1024));
        let mut previous: Option<(StableId, StableId)> = None;
        for _ in 0..count {
            let a = StableId(u128::decode(reader)?);
            let b = StableId(u128::decode(reader)?);
            if a >= b || previous.is_some_and(|prior| prior >= (a, b)) {
                return Err(StateDecodeError::Invalid);
            }
            previous = Some((a, b));
            let touching = bool::decode(reader)?;
            let point_count = u8::decode(reader)?;
            if point_count > 4 {
                return Err(StateDecodeError::Invalid);
            }
            let mut points = [ContactPoint::default(); 4];
            for point in &mut points[..usize::from(point_count)] {
                let feature = u32::decode(reader)?;
                let normal_impulse = N::decode(reader)?;
                let t0 = N::decode(reader)?;
                let t1 = N::decode(reader)?;
                if !normal_impulse.is_finite()
                    || normal_impulse < N::ZERO
                    || !t0.is_finite()
                    || !t1.is_finite()
                {
                    return Err(StateDecodeError::Invalid);
                }
                *point = ContactPoint {
                    feature,
                    normal_impulse,
                    tangent_impulse: [t0, t1],
                };
            }
            pairs.push(ContactPair {
                a,
                b,
                touching,
                count: point_count,
                points,
            });
        }
        Ok(Self { pairs })
    }
}
