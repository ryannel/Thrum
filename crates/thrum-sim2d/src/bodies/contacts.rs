//! A touching pair's contact, kept as world state, and the events a step reports.
use thrum_core::{
    StableId,
    profile::{
        Digest, Number as N, StateDecode, StateDecodeError, StateEncode, StateReader, Vector,
    },
};

/// One contact point a pair keeps between ticks: which features touch and the impulses
/// the solver left on it, which start the next tick's solve.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct KeptPoint {
    pub(super) feature: u32,
    pub(super) normal_impulse: N,
    pub(super) tangent_impulse: N,
}

/// A pair of bodies close enough to touch within a tick.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Pair {
    /// The lesser stable identity.
    pub(super) a: StableId,
    /// The greater stable identity.
    pub(super) b: StableId,
    /// Whether the pair touched in the tick that left it.
    pub(super) touching: bool,
    pub(super) centre: Vector,
    pub(super) normal: Vector,
    pub(super) count: u8,
    pub(super) points: [KeptPoint; 2],
}

impl Pair {
    pub(super) fn kept(&self) -> &[KeptPoint] {
        &self.points[..usize::from(self.count)]
    }
}

/// Every pair's contact, in the pairs' fixed order: by the two bodies' stable identities.
///
/// This is world state: the next tick's result depends on it. Keep it in the game's
/// authority resources so the world digest, the undo journal and a baseline cover it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Contacts {
    pub(super) pairs: Vec<Pair>,
    // The original trace format carries warm starts only. Editable worlds also
    // retain event geometry and the identities of stationary supports.
    pub(super) supports: Option<Vec<StableId>>,
}

impl Contacts {
    /// No pairs.
    pub fn new() -> Self {
        Self::default()
    }
    /// Track support additions and preserve the last geometry of ended pairs
    /// across saves. Use this format for worlds with editable fixed collision.
    pub fn editable() -> Self {
        Self {
            pairs: Vec::new(),
            supports: Some(Vec::new()),
        }
    }

    /// Treat a relocated fixed support as newly placed on the next step.
    pub fn moved_support(&mut self, id: StableId) {
        if let Some(ids) = &mut self.supports
            && let Ok(i) = ids.binary_search(&id)
        {
            ids.remove(i);
        }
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
    /// The stable identities of each touching pair, in the fixed order.
    pub fn touching_pairs(&self) -> impl Iterator<Item = (StableId, StableId)> + '_ {
        self.pairs
            .iter()
            .filter(|pair| pair.touching)
            .map(|pair| (pair.a, pair.b))
    }
    /// How many points each touching pair rests on and the normal impulse on them, in the
    /// same order as [`Self::touching_pairs`].
    pub fn touching_loads(&self) -> impl Iterator<Item = (usize, N)> + '_ {
        let touching = self.pairs.iter().filter(|pair| pair.touching);
        touching.map(|pair| {
            let kept = pair.kept();
            let load = |sum, point: &KeptPoint| sum + point.normal_impulse;
            (kept.len(), kept.iter().fold(N::ZERO, load))
        })
    }
}

impl StateEncode for Contacts {
    fn encode(&self, digest: &mut Digest<'_>) {
        if let Some(ids) = &self.supports {
            u64::MAX.encode(digest);
            (ids.len() as u64).encode(digest);
            for id in ids {
                id.0.encode(digest);
            }
        }
        u64::try_from(self.pairs.len())
            .expect("pair count fits")
            .encode(digest);
        for pair in &self.pairs {
            pair.a.0.encode(digest);
            pair.b.0.encode(digest);
            pair.touching.encode(digest);
            pair.count.encode(digest);
            if self.supports.is_some() {
                pair.centre.encode(digest);
                pair.normal.encode(digest);
            }
            for point in pair.kept() {
                point.feature.encode(digest);
                point.normal_impulse.encode(digest);
                point.tangent_impulse.encode(digest);
            }
        }
    }
}

impl StateDecode for Contacts {
    fn decode(reader: &mut StateReader<'_>) -> Result<Self, StateDecodeError> {
        let mut length = u64::decode(reader)?;
        let supports = if length == u64::MAX {
            let count =
                usize::try_from(u64::decode(reader)?).map_err(|_| StateDecodeError::Invalid)?;
            reader.charge_allocation(
                count
                    .checked_mul(size_of::<StableId>())
                    .ok_or(StateDecodeError::Limit)?,
            )?;
            let mut ids = Vec::with_capacity(count);
            for _ in 0..count {
                let id = StableId(u128::decode(reader)?);
                if ids.last().is_some_and(|last| *last >= id) {
                    return Err(StateDecodeError::Invalid);
                }
                ids.push(id);
            }
            length = u64::decode(reader)?;
            Some(ids)
        } else {
            None
        };
        let count = usize::try_from(length).map_err(|_| StateDecodeError::Invalid)?;
        reader.charge_allocation(
            count
                .checked_mul(size_of::<Pair>())
                .ok_or(StateDecodeError::Limit)?,
        )?;
        let mut pairs = Vec::with_capacity(count);
        for _ in 0..count {
            let a = StableId(u128::decode(reader)?);
            let b = StableId(u128::decode(reader)?);
            let touching = bool::decode(reader)?;
            let kept = u8::decode(reader)?;
            if !(1..=2).contains(&kept) || a >= b {
                return Err(StateDecodeError::Invalid);
            }
            let (centre, normal) = if supports.is_some() {
                let centre = Vector::decode(reader)?;
                let normal = Vector::decode(reader)?;
                if !centre.is_finite() || !normal.is_finite() {
                    return Err(StateDecodeError::Invalid);
                }
                (centre, normal)
            } else {
                (Vector::default(), Vector::default())
            };
            let mut points = [KeptPoint::default(); 2];
            for point in &mut points[..usize::from(kept)] {
                *point = KeptPoint {
                    feature: u32::decode(reader)?,
                    normal_impulse: N::decode(reader)?,
                    tangent_impulse: N::decode(reader)?,
                };
                if !point.normal_impulse.is_finite()
                    || !point.tangent_impulse.is_finite()
                    || point.normal_impulse < N::ZERO
                {
                    return Err(StateDecodeError::Invalid);
                }
            }
            if pairs
                .last()
                .is_some_and(|last: &Pair| (last.a, last.b) >= (a, b))
            {
                return Err(StateDecodeError::Invalid);
            }
            pairs.push(Pair {
                a,
                b,
                touching,
                centre,
                normal,
                count: kept,
                points,
            });
        }
        Ok(Self { pairs, supports })
    }
}

/// What happened to a pair in a tick.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ContactEventKind {
    /// The pair began to touch.
    Begin,
    /// The pair's normal impulse in the tick was above the report threshold.
    Pressed,
    /// The pair stopped touching, or one of its bodies is gone.
    End,
}

/// One contact event. A step reports them pair by pair in the pairs' fixed order, and
/// for one pair in the order begin, press, end.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ContactEvent {
    /// What happened.
    pub kind: ContactEventKind,
    /// The lesser stable identity.
    pub a: StableId,
    /// The greater stable identity.
    pub b: StableId,
    /// The middle of the contact points, retained on separation in editable worlds.
    pub point: Vector,
    /// The normal from `a` toward `b`, retained on separation in editable worlds.
    pub normal: Vector,
    /// The speed of approach along the normal: the speed at the start of the tick,
    /// quickened by gravity across the gap that was left. Never negative.
    pub speed: N,
    /// The normal impulse the pair exchanged in the tick, along `normal`.
    pub impulse: N,
}
