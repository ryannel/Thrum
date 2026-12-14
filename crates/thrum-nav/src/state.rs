//! Mechanism 3's nav state: which tiles are usable, their generations, the
//! queue of tiles waiting and its credit, with mechanism 13's nav gates and
//! mechanism 11's routes. It is authority state: a few whole numbers for each
//! tile and gate and no tile geometry.

use std::collections::BTreeMap;

use thrum_core::{
    StableId,
    profile::{Digest, Number, StateDecode, StateDecodeError, StateEncode, StateReader},
};
use thrum_sim3d::Vector3;

use crate::{agent::tile_coord_fits_grid, route::Route};

/// A nav link as the nav state holds it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LinkState {
    /// Near end (the start of a one-way link).
    pub start: Vector3,
    /// Far end.
    pub end: Vector3,
    /// What sort of link it is, the game's number.
    pub kind: u32,
    /// Whether it may be taken in both directions.
    pub bidirectional: bool,
    /// Cost in path length units, or none for the straight distance between
    /// the attached ends.
    pub cost: Option<Number>,
    /// Whether it is open.
    pub open: bool,
    /// Rises on each change to the link.
    pub generation: u32,
    /// Whether a rule added it while the level runs, rather than the level
    /// declaring it.
    pub added: bool,
}

/// A nav gate as the nav state holds it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GateState {
    /// What sort of gate it is, the game's number.
    pub kind: u32,
    /// The lock number a filter must hold to pass it shut, zero for none.
    pub lock: u32,
    /// Whether it is open.
    pub open: bool,
    /// Rises on each change to whether it is open or to its lock number.
    pub generation: u32,
}

/// Where a tile known to the nav state stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TileStatus {
    /// Waiting in the queue.
    Queued,
    /// Admitted this tick. It becomes usable on the next.
    Admitted,
    /// Answers queries.
    Usable,
}

/// One tile the nav state knows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TileSlot {
    /// Rises each time the level changes under the tile.
    pub generation: u32,
    /// Queued, admitted or usable.
    pub status: TileStatus,
}

/// A tile waiting in the queue.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Queued {
    /// The tile.
    pub coord: [i32; 2],
    /// Its admitted cost, once worked out from the level.
    pub cost: Option<u64>,
    /// Whether it changed and waits at the front of the queue.
    pub front: bool,
}

/// The nav state of one nav agent.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct NavState {
    pub(crate) slots: BTreeMap<[i32; 2], TileSlot>,
    pub(crate) queue: Vec<Queued>,
    pub(crate) credit: u64,
    /// Highest generation any tile has had, so a tile that returns after
    /// being dropped never takes a generation a held path remembers.
    pub(crate) high: u32,
    /// Each nav gate the level declares, by identity.
    pub(crate) gates: BTreeMap<u16, GateState>,
    /// Highest generation any gate has had.
    pub(crate) gate_high: u32,
    /// Each route, by the character that holds it, in entity order.
    pub(crate) routes: BTreeMap<StableId, Route>,
    /// The last route the route pass served a search for.
    pub(crate) cursor: Option<StableId>,
    /// Each nav link declared by the level or added by a rule, by identity.
    pub(crate) links: BTreeMap<u32, LinkState>,
    /// Highest generation any nav link has had.
    pub(crate) link_high: u32,
}

impl NavState {
    /// Every tile the state knows, in grid order.
    pub fn slots(&self) -> impl Iterator<Item = ([i32; 2], TileSlot)> + '_ {
        self.slots.iter().map(|(coord, slot)| (*coord, *slot))
    }

    /// One tile.
    pub fn slot(&self, coord: [i32; 2]) -> Option<TileSlot> {
        self.slots.get(&coord).copied()
    }

    /// The queue in its order.
    pub fn queue(&self) -> &[Queued] {
        &self.queue
    }

    /// Work admitted but not yet spent.
    pub fn credit(&self) -> u64 {
        self.credit
    }

    /// A nav gate's state.
    pub fn gate(&self, id: u16) -> Option<GateState> {
        self.gates.get(&id).copied()
    }

    /// Every nav gate, by identity.
    pub fn gates(&self) -> impl Iterator<Item = (u16, GateState)> + '_ {
        self.gates.iter().map(|(id, gate)| (*id, *gate))
    }

    /// A nav link's state.
    pub fn link(&self, id: u32) -> Option<LinkState> {
        self.links.get(&id).copied()
    }

    /// Every nav link, by identity.
    pub fn links(&self) -> impl Iterator<Item = (u32, LinkState)> + '_ {
        self.links.iter().map(|(id, link)| (*id, *link))
    }

    /// Characters that hold a route, in entity order.
    pub fn routed(&self) -> impl Iterator<Item = StableId> + '_ {
        self.routes.keys().copied()
    }

    /// The last route the route pass served a search for.
    pub fn cursor(&self) -> Option<StableId> {
        self.cursor
    }

    /// Tiles that answer queries.
    pub fn usable(&self) -> usize {
        self.slots
            .values()
            .filter(|slot| slot.status == TileStatus::Usable)
            .count()
    }
}

fn status_code(status: TileStatus) -> u8 {
    match status {
        TileStatus::Queued => 0,
        TileStatus::Admitted => 1,
        TileStatus::Usable => 2,
    }
}

impl StateEncode for NavState {
    fn encode(&self, digest: &mut Digest<'_>) {
        (self.slots.len() as u64).encode(digest);
        for (coord, slot) in &self.slots {
            coord[0].encode(digest);
            coord[1].encode(digest);
            slot.generation.encode(digest);
            status_code(slot.status).encode(digest);
        }
        (self.queue.len() as u64).encode(digest);
        for entry in &self.queue {
            entry.coord[0].encode(digest);
            entry.coord[1].encode(digest);
            entry.cost.is_some().encode(digest);
            entry.cost.unwrap_or(0).encode(digest);
            entry.front.encode(digest);
        }
        self.credit.encode(digest);
        self.high.encode(digest);
        (self.gates.len() as u64).encode(digest);
        for (id, gate) in &self.gates {
            id.encode(digest);
            gate.kind.encode(digest);
            gate.lock.encode(digest);
            gate.open.encode(digest);
            gate.generation.encode(digest);
        }
        self.gate_high.encode(digest);
        (self.routes.len() as u64).encode(digest);
        for (id, route) in &self.routes {
            id.0.encode(digest);
            route.encode(digest);
        }
        let has_links = !self.links.is_empty() || self.link_high != 0;
        let tag = u8::from(self.cursor.is_some()) | if has_links { 2 } else { 0 };
        tag.encode(digest);
        self.cursor.map_or(0, |id| id.0).encode(digest);
        if has_links {
            (self.links.len() as u64).encode(digest);
            for (id, link) in &self.links {
                id.encode(digest);
                [link.start.x, link.start.y, link.start.z].encode(digest);
                [link.end.x, link.end.y, link.end.z].encode(digest);
                link.kind.encode(digest);
                link.bidirectional.encode(digest);
                link.cost.is_some().encode(digest);
                link.cost.unwrap_or(Number::ZERO).encode(digest);
                link.open.encode(digest);
                link.generation.encode(digest);
                link.added.encode(digest);
            }
            self.link_high.encode(digest);
        }
    }

    fn is_finite(&self) -> bool {
        self.routes.values().all(StateEncode::is_finite)
            && self.links.values().all(|link| {
                [link.start.x, link.start.y, link.start.z].is_finite()
                    && [link.end.x, link.end.y, link.end.z].is_finite()
                    && link.cost.is_none_or(|c| c.is_finite())
            })
    }
}

impl StateDecode for NavState {
    fn decode(reader: &mut StateReader<'_>) -> Result<Self, StateDecodeError> {
        let count = u64::decode(reader)?;
        let count = usize::try_from(count).map_err(|_| StateDecodeError::Limit)?;
        reader.charge_allocation(count.saturating_mul(48))?;
        let mut slots = BTreeMap::new();
        for _ in 0..count {
            let coord = [i32::decode(reader)?, i32::decode(reader)?];
            if !tile_coord_fits_grid(coord) {
                return Err(StateDecodeError::Invalid);
            }
            let generation = u32::decode(reader)?;
            let status = match u8::decode(reader)? {
                0 => TileStatus::Queued,
                1 => TileStatus::Admitted,
                2 => TileStatus::Usable,
                _ => return Err(StateDecodeError::Invalid),
            };
            if slots
                .insert(coord, TileSlot { generation, status })
                .is_some()
            {
                return Err(StateDecodeError::Invalid);
            }
        }
        let count = u64::decode(reader)?;
        let count = usize::try_from(count).map_err(|_| StateDecodeError::Limit)?;
        reader.charge_allocation(count.saturating_mul(size_of::<Queued>()))?;
        let mut queue = Vec::with_capacity(count);
        for _ in 0..count {
            let coord = [i32::decode(reader)?, i32::decode(reader)?];
            let known = bool::decode(reader)?;
            let cost = u64::decode(reader)?;
            let front = bool::decode(reader)?;
            if slots
                .get(&coord)
                .is_none_or(|s| s.status != TileStatus::Queued)
            {
                return Err(StateDecodeError::Invalid);
            }
            queue.push(Queued {
                coord,
                cost: known.then_some(cost),
                front,
            });
        }
        let credit = u64::decode(reader)?;
        let high = u32::decode(reader)?;
        let count = usize::try_from(u64::decode(reader)?).map_err(|_| StateDecodeError::Limit)?;
        reader.charge_allocation(count.saturating_mul(48))?;
        let mut gates = BTreeMap::new();
        for _ in 0..count {
            let id = u16::decode(reader)?;
            let gate = GateState {
                kind: u32::decode(reader)?,
                lock: u32::decode(reader)?,
                open: bool::decode(reader)?,
                generation: u32::decode(reader)?,
            };
            if gates.insert(id, gate).is_some() {
                return Err(StateDecodeError::Invalid);
            }
        }
        let gate_high = u32::decode(reader)?;
        let count = usize::try_from(u64::decode(reader)?).map_err(|_| StateDecodeError::Limit)?;
        reader.charge_allocation(count.saturating_mul(256))?;
        let mut routes = BTreeMap::new();
        for _ in 0..count {
            let id = StableId(u128::decode(reader)?);
            if routes.insert(id, Route::decode(reader)?).is_some() {
                return Err(StateDecodeError::Invalid);
            }
        }
        let tag = u8::decode(reader)?;
        if tag > 3 {
            return Err(StateDecodeError::Invalid);
        }
        let known = tag & 1 != 0;
        let has_links = tag & 2 != 0;
        let cursor = u128::decode(reader)?;
        if !known && cursor != 0 {
            return Err(StateDecodeError::Invalid);
        }
        let mut links = BTreeMap::new();
        let mut link_high = 0;
        if has_links {
            let count =
                usize::try_from(u64::decode(reader)?).map_err(|_| StateDecodeError::Limit)?;
            reader.charge_allocation(count.saturating_mul(64))?;
            for _ in 0..count {
                let id = u32::decode(reader)?;
                let [sx, sy, sz] = <[Number; 3]>::decode(reader)?;
                let [ex, ey, ez] = <[Number; 3]>::decode(reader)?;
                let kind = u32::decode(reader)?;
                let bidirectional = bool::decode(reader)?;
                let has_cost = bool::decode(reader)?;
                let cost_val = Number::decode(reader)?;
                if (!has_cost && cost_val != Number::ZERO)
                    || !cost_val.is_finite()
                    || cost_val < Number::ZERO
                {
                    return Err(StateDecodeError::Invalid);
                }
                let open = bool::decode(reader)?;
                let generation = u32::decode(reader)?;
                let added = bool::decode(reader)?;
                let link = LinkState {
                    start: Vector3::new(sx, sy, sz),
                    end: Vector3::new(ex, ey, ez),
                    kind,
                    bidirectional,
                    cost: has_cost.then_some(cost_val),
                    open,
                    generation,
                    added,
                };
                if links.insert(id, link).is_some() {
                    return Err(StateDecodeError::Invalid);
                }
            }
            link_high = u32::decode(reader)?;
            if links.is_empty() && link_high == 0 {
                return Err(StateDecodeError::Invalid);
            }
        }
        Ok(Self {
            slots,
            queue,
            credit,
            high,
            gates,
            gate_high,
            routes,
            cursor: known.then_some(StableId(cursor)),
            links,
            link_high,
        })
    }
}
