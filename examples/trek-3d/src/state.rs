//! The trek's authority: walkers in the registered world, and the resources a
//! rewind restores (the gate, each walker's goal and held path, and the nav
//! state of both nav agents).

use thrum_core::profile::{
    Digest, Number as N, StateDecode, StateDecodeError, StateEncode, StateReader,
};
use thrum_nav::{NavPath, NavState, PathOutcome};
use thrum_sim3d::Vector3 as V;

/// Walkers, one for each nav agent.
pub const WALKERS: usize = 2;

fn encode_vector(value: V, digest: &mut Digest<'_>) {
    [value.x, value.y, value.z].encode(digest);
}

fn vector_finite(value: V) -> bool {
    [value.x, value.y, value.z].is_finite()
}

fn decode_vector(reader: &mut StateReader<'_>) -> Result<V, StateDecodeError> {
    let [x, y, z] = <[N; 3]>::decode(reader)?;
    Ok(V::new(x, y, z))
}

fn length(count: usize) -> u64 {
    u64::try_from(count).unwrap_or(u64::MAX)
}

fn decode_length(reader: &mut StateReader<'_>, each: usize) -> Result<usize, StateDecodeError> {
    let count = usize::try_from(u64::decode(reader)?).map_err(|_| StateDecodeError::Limit)?;
    reader.charge_allocation(count.saturating_mul(each))?;
    Ok(count)
}

/// A walker in the registered world: where its foot stands and its nav agent.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Walker {
    /// Foot position.
    pub foot: V,
    /// Index of its nav agent.
    pub agent: u32,
}

impl StateEncode for Walker {
    fn encode(&self, digest: &mut Digest<'_>) {
        encode_vector(self.foot, digest);
        self.agent.encode(digest);
    }
    fn is_finite(&self) -> bool {
        vector_finite(self.foot)
    }
}

impl StateDecode for Walker {
    fn decode(reader: &mut StateReader<'_>) -> Result<Self, StateDecodeError> {
        let foot = decode_vector(reader)?;
        let agent = u32::decode(reader)?;
        if usize::try_from(agent).map_or(true, |agent| agent >= WALKERS) {
            return Err(StateDecodeError::Invalid);
        }
        Ok(Self { foot, agent })
    }
}

/// A path a walker holds: the goal it was asked for, its corners, how its
/// search ended and the generation of every tile it crosses.
#[derive(Debug, Clone, PartialEq)]
pub struct HeldPath {
    /// The goal the path was found for.
    pub goal: V,
    /// Corners to walk to in turn.
    pub corners: Vec<V>,
    /// How the search ended.
    pub outcome: PathOutcome,
    /// Each tile crossed, with its generation when the path was found.
    pub generations: Vec<([i32; 2], u32)>,
}

impl HeldPath {
    /// Hold a path found for a goal.
    pub fn new(goal: V, path: NavPath) -> Self {
        Self {
            goal,
            corners: path.corners,
            outcome: path.outcome,
            generations: path.generations,
        }
    }

    /// The path as the mesh's queries take it.
    pub fn path(&self) -> NavPath {
        NavPath {
            corridor: Vec::new(),
            corners: self.corners.clone(),
            outcome: self.outcome,
            visited: 0,
            coarse: 0,
            generations: self.generations.clone(),
            cost: N::ZERO,
            crossings: Vec::new(),
            links: Vec::new(),
            filter: thrum_nav::NavFilter::new(),
        }
    }

    /// The last corner.
    pub fn end(&self) -> Option<V> {
        self.corners.last().copied()
    }
}

fn outcome_code(outcome: PathOutcome) -> u8 {
    match outcome {
        PathOutcome::Complete => 0,
        PathOutcome::Incomplete => 1,
        PathOutcome::NoWay => 2,
    }
}

impl StateEncode for HeldPath {
    fn encode(&self, digest: &mut Digest<'_>) {
        encode_vector(self.goal, digest);
        length(self.corners.len()).encode(digest);
        for corner in &self.corners {
            encode_vector(*corner, digest);
        }
        outcome_code(self.outcome).encode(digest);
        length(self.generations.len()).encode(digest);
        for (tile, generation) in &self.generations {
            tile.encode(digest);
            generation.encode(digest);
        }
    }
    fn is_finite(&self) -> bool {
        vector_finite(self.goal) && self.corners.iter().all(|corner| vector_finite(*corner))
    }
}

impl StateDecode for HeldPath {
    fn decode(reader: &mut StateReader<'_>) -> Result<Self, StateDecodeError> {
        let goal = decode_vector(reader)?;
        let count = decode_length(reader, size_of::<V>())?;
        let mut corners = Vec::with_capacity(count);
        for _ in 0..count {
            corners.push(decode_vector(reader)?);
        }
        let outcome = match u8::decode(reader)? {
            0 => PathOutcome::Complete,
            1 => PathOutcome::Incomplete,
            2 => PathOutcome::NoWay,
            _ => return Err(StateDecodeError::Invalid),
        };
        let count = decode_length(reader, size_of::<([i32; 2], u32)>())?;
        let mut generations = Vec::with_capacity(count);
        for _ in 0..count {
            generations.push((<[i32; 2]>::decode(reader)?, u32::decode(reader)?));
        }
        Ok(Self {
            goal,
            corners,
            outcome,
            generations,
        })
    }
}

/// The resources a rewind restores. The tile bytes are derived and kept apart.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct TrekState {
    /// Whether the gate closes the wall's gap.
    pub gate: bool,
    /// Each walker's goal, as an index into the trace's goals, if it has one.
    pub goals: [Option<u8>; WALKERS],
    /// Each walker's held path.
    pub paths: [Option<HeldPath>; WALKERS],
    /// The nav state of each nav agent: usable tiles, generations, the queue
    /// and its credit.
    pub nav: [NavState; WALKERS],
}

impl StateEncode for TrekState {
    fn encode(&self, digest: &mut Digest<'_>) {
        self.gate.encode(digest);
        for goal in self.goals {
            goal.is_some().encode(digest);
            goal.unwrap_or(0).encode(digest);
        }
        for path in &self.paths {
            path.is_some().encode(digest);
            if let Some(path) = path {
                path.encode(digest);
            }
        }
        for nav in &self.nav {
            nav.encode(digest);
        }
    }
    fn is_finite(&self) -> bool {
        self.paths.iter().flatten().all(StateEncode::is_finite)
            && self.nav.iter().all(StateEncode::is_finite)
    }
}

impl StateDecode for TrekState {
    fn decode(reader: &mut StateReader<'_>) -> Result<Self, StateDecodeError> {
        let gate = bool::decode(reader)?;
        let mut goals = [None; WALKERS];
        for goal in &mut goals {
            let known = bool::decode(reader)?;
            let index = u8::decode(reader)?;
            if !known && index != 0 {
                return Err(StateDecodeError::Invalid);
            }
            *goal = known.then_some(index);
        }
        let mut paths = [const { None }; WALKERS];
        for path in &mut paths {
            if bool::decode(reader)? {
                *path = Some(HeldPath::decode(reader)?);
            }
        }
        let nav = [NavState::decode(reader)?, NavState::decode(reader)?];
        Ok(Self {
            gate,
            goals,
            paths,
            nav,
        })
    }
}
