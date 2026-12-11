//! Mechanism 12's query filter: plain data every search, route and question
//! takes, which changes what a search costs and where it may go and nothing
//! about the mesh.
//!
//! What a filter says of nav link kinds comes with nav links, in WP4, beside
//! the area costs here: a refusal and a scale for each kind.

use thrum_core::profile::{
    Digest, Number, StateDecode, StateDecodeError, StateEncode, StateReader,
};

use crate::MAX_AREA;

const AREAS: usize = MAX_AREA as usize + 1;

/// For each nav area a cost multiplier or a refusal, and what the asker may
/// do at a shut nav gate.
#[derive(Debug, Clone, PartialEq)]
pub struct NavFilter {
    costs: [Number; AREAS],
    refused: u64,
    /// The cost added for opening a shut gate, if the asker may.
    opens: Option<Number>,
    /// Lock numbers held, sorted and without repeats.
    keys: Vec<u32>,
}

impl Default for NavFilter {
    fn default() -> Self {
        Self::new()
    }
}

impl NavFilter {
    /// The default filter: every area at a cost of one, open gates only.
    pub fn new() -> Self {
        Self {
            costs: [Number::ONE; AREAS],
            refused: 0,
            opens: None,
            keys: Vec::new(),
        }
    }

    /// The same filter with an area's cost multiplied by `multiplier`, which
    /// must be finite and above zero. An area above [`MAX_AREA`] is ignored.
    #[must_use]
    pub fn cost(mut self, area: u8, multiplier: Number) -> Self {
        if let Some(cost) = self.costs.get_mut(usize::from(area))
            && multiplier.is_finite()
            && multiplier > Number::ZERO
        {
            *cost = multiplier;
            self.refused &= !(1 << area);
        }
        self
    }

    /// The same filter refusing an area: no search crosses it.
    #[must_use]
    pub fn refuse(mut self, area: u8) -> Self {
        if area <= MAX_AREA {
            self.refused |= 1 << area;
        }
        self
    }

    /// The same filter allowed to open shut gates, at an added cost for each
    /// in the units of a path's length.
    #[must_use]
    pub fn opens_gates(mut self, cost: Number) -> Self {
        self.opens = Some(if cost.is_finite() {
            cost.max(Number::ZERO)
        } else {
            Number::ZERO
        });
        self
    }

    /// The same filter holding a lock number. It opens a locked gate only if
    /// it may also open gates.
    #[must_use]
    pub fn key(mut self, lock: u32) -> Self {
        if let Err(at) = self.keys.binary_search(&lock) {
            self.keys.insert(at, lock);
        }
        self
    }

    /// Whether the area is refused.
    pub fn refuses(&self, area: u8) -> bool {
        area > MAX_AREA || self.refused & (1 << area) != 0
    }

    /// An area's cost multiplier, none when it is refused.
    pub fn multiplier(&self, area: u8) -> Option<Number> {
        (!self.refuses(area)).then(|| self.costs[usize::from(area)])
    }

    /// The cost the filter adds for opening a shut gate, if it may.
    pub fn gate_cost(&self) -> Option<Number> {
        self.opens
    }

    /// The lock numbers the filter holds.
    pub fn keys(&self) -> &[u32] {
        &self.keys
    }

    /// Whether a search under the filter crosses a gate as it stands, and at
    /// what added cost: an open gate at none, a shut one only if the filter
    /// may open gates and, when it is locked, holds its lock number.
    pub fn crosses(&self, open: bool, lock: u32) -> Option<Number> {
        if open {
            return Some(Number::ZERO);
        }
        let cost = self.opens?;
        (lock == 0 || self.keys.binary_search(&lock).is_ok()).then_some(cost)
    }

    /// The lowest multiplier among the areas it takes, which scales an
    /// estimate so it stays a lower bound. One when it takes none.
    pub fn lowest(&self) -> Number {
        (0..=MAX_AREA)
            .filter_map(|area| self.multiplier(area))
            .reduce(Number::min)
            .unwrap_or(Number::ONE)
    }
}

impl StateEncode for NavFilter {
    /// Only the areas whose cost is not one, so the default filter is a few bytes.
    fn encode(&self, digest: &mut Digest<'_>) {
        let changed: Vec<u8> = (0..=MAX_AREA)
            .filter(|&a| self.costs[usize::from(a)] != Number::ONE)
            .collect();
        (changed.len() as u64).encode(digest);
        for area in changed {
            area.encode(digest);
            self.costs[usize::from(area)].encode(digest);
        }
        self.refused.encode(digest);
        self.opens.is_some().encode(digest);
        self.opens.unwrap_or(Number::ZERO).encode(digest);
        (self.keys.len() as u64).encode(digest);
        for key in &self.keys {
            key.encode(digest);
        }
    }

    fn is_finite(&self) -> bool {
        self.costs.iter().all(StateEncode::is_finite)
            && self.opens.is_none_or(|cost| cost.is_finite())
    }
}

impl StateDecode for NavFilter {
    fn decode(reader: &mut StateReader<'_>) -> Result<Self, StateDecodeError> {
        let mut filter = Self::new();
        let count = u64::decode(reader)?;
        if count > AREAS as u64 {
            return Err(StateDecodeError::Invalid);
        }
        for _ in 0..count {
            let area = u8::decode(reader)?;
            let cost = Number::decode(reader)?;
            if area > MAX_AREA || !cost.is_finite() || cost <= Number::ZERO {
                return Err(StateDecodeError::Invalid);
            }
            filter.costs[usize::from(area)] = cost;
        }
        filter.refused = u64::decode(reader)?;
        let opens = bool::decode(reader)?;
        let cost = Number::decode(reader)?;
        if (!opens && cost != Number::ZERO) || !cost.is_finite() || cost < Number::ZERO {
            return Err(StateDecodeError::Invalid);
        }
        filter.opens = opens.then_some(cost);
        let count = usize::try_from(u64::decode(reader)?).map_err(|_| StateDecodeError::Limit)?;
        reader.charge_allocation(count.saturating_mul(4))?;
        for _ in 0..count {
            filter.keys.push(u32::decode(reader)?);
        }
        if !filter.keys.windows(2).all(|pair| pair[0] < pair[1]) {
            return Err(StateDecodeError::Invalid);
        }
        Ok(filter)
    }
}
