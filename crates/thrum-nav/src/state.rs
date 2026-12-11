//! Mechanism 3's nav state: which tiles are usable, their generations, the
//! queue of tiles waiting and its credit. It is authority state, a few whole
//! numbers for each tile and no geometry.

use std::collections::BTreeMap;

use thrum_core::profile::{Digest, StateDecode, StateDecodeError, StateEncode, StateReader};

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
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct NavState {
    pub(crate) slots: BTreeMap<[i32; 2], TileSlot>,
    pub(crate) queue: Vec<Queued>,
    pub(crate) credit: u64,
    /// Highest generation any tile has had, so a tile that returns after
    /// being dropped never takes a generation a held path remembers.
    pub(crate) high: u32,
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
    }

    fn is_finite(&self) -> bool {
        true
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
        Ok(Self {
            slots,
            queue,
            credit,
            high,
        })
    }
}
