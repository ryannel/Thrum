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

/// For each nav area a cost multiplier or a refusal, for each nav link kind a
/// cost scale or a refusal, and what the asker may do at a shut nav gate.
#[derive(Debug, Clone, PartialEq)]
pub struct NavFilter {
    costs: [Number; AREAS],
    refused: u64,
    /// The cost added for opening a shut gate, if the asker may.
    opens: Option<Number>,
    /// Lock numbers held, sorted and without repeats.
    keys: Vec<u32>,
    /// Nav link kinds whose cost is scaled, sorted by kind.
    link_scales: Vec<(u32, Number)>,
    /// Nav link kinds refused, sorted and without repeats.
    refused_links: Vec<u32>,
}

impl Default for NavFilter {
    fn default() -> Self {
        Self::new()
    }
}

impl NavFilter {
    /// The default filter: every area at a cost of one, every link kind at a
    /// scale of one, open gates only.
    pub fn new() -> Self {
        Self {
            costs: [Number::ONE; AREAS],
            refused: 0,
            opens: None,
            keys: Vec::new(),
            link_scales: Vec::new(),
            refused_links: Vec::new(),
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

    /// The same filter scaling a nav link kind's cost by `scale`, which must
    /// be finite and above zero.
    #[must_use]
    pub fn link_scale(mut self, kind: u32, scale: Number) -> Self {
        if scale.is_finite() && scale > Number::ZERO {
            if let Ok(at) = self.refused_links.binary_search(&kind) {
                self.refused_links.remove(at);
            }
            match self.link_scales.binary_search_by_key(&kind, |(k, _)| *k) {
                Ok(at) => {
                    if scale == Number::ONE {
                        let _ = self.link_scales.remove(at);
                    } else {
                        self.link_scales[at].1 = scale;
                    }
                }
                Err(at) if scale != Number::ONE => {
                    self.link_scales.insert(at, (kind, scale));
                }
                Err(_) => {}
            }
        }
        self
    }

    /// The same filter refusing a nav link kind: no search takes it.
    #[must_use]
    pub fn refuse_link(mut self, kind: u32) -> Self {
        if let Ok(at) = self.link_scales.binary_search_by_key(&kind, |(k, _)| *k) {
            let _ = self.link_scales.remove(at);
        }
        if let Err(at) = self.refused_links.binary_search(&kind) {
            self.refused_links.insert(at, kind);
        }
        self
    }

    /// Whether a nav link kind is refused.
    pub fn refuses_link(&self, kind: u32) -> bool {
        self.refused_links.binary_search(&kind).is_ok()
    }

    /// A nav link kind's cost scale, none when it is refused.
    pub fn link_multiplier(&self, kind: u32) -> Option<Number> {
        if self.refuses_link(kind) {
            return None;
        }
        Some(
            self.link_scales
                .binary_search_by_key(&kind, |(k, _)| *k)
                .map_or(Number::ONE, |at| self.link_scales[at].1),
        )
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

    /// The lowest multiplier among the areas and nav link scales it takes,
    /// which scales an estimate so it stays a lower bound. One when it takes
    /// none.
    pub fn lowest(&self) -> Number {
        let areas = (0..=MAX_AREA)
            .filter_map(|area| self.multiplier(area))
            .reduce(Number::min);
        let links = self.link_scales.iter().map(|&(_, s)| s).reduce(Number::min);
        match (areas, links) {
            (Some(a), Some(l)) => a.min(l),
            (Some(a), None) => a,
            (None, Some(l)) => l,
            (None, None) => Number::ONE,
        }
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
        let has_links = !self.link_scales.is_empty() || !self.refused_links.is_empty();
        let tag = u8::from(self.opens.is_some()) | if has_links { 2 } else { 0 };
        tag.encode(digest);
        self.opens.unwrap_or(Number::ZERO).encode(digest);
        (self.keys.len() as u64).encode(digest);
        for key in &self.keys {
            key.encode(digest);
        }
        if has_links {
            (self.link_scales.len() as u64).encode(digest);
            for &(kind, scale) in &self.link_scales {
                kind.encode(digest);
                scale.encode(digest);
            }
            (self.refused_links.len() as u64).encode(digest);
            for &kind in &self.refused_links {
                kind.encode(digest);
            }
        }
    }

    fn is_finite(&self) -> bool {
        self.costs.iter().all(StateEncode::is_finite)
            && self.opens.is_none_or(|cost| cost.is_finite())
            && self.link_scales.iter().all(|(_, s)| s.is_finite())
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
        let tag = u8::decode(reader)?;
        if tag > 3 {
            return Err(StateDecodeError::Invalid);
        }
        let opens = tag & 1 != 0;
        let has_links = tag & 2 != 0;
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
        if has_links {
            let count =
                usize::try_from(u64::decode(reader)?).map_err(|_| StateDecodeError::Limit)?;
            reader.charge_allocation(count.saturating_mul(8))?;
            for _ in 0..count {
                let kind = u32::decode(reader)?;
                let scale = Number::decode(reader)?;
                if !scale.is_finite() || scale <= Number::ZERO || scale == Number::ONE {
                    return Err(StateDecodeError::Invalid);
                }
                filter.link_scales.push((kind, scale));
            }
            if !filter
                .link_scales
                .windows(2)
                .all(|pair| pair[0].0 < pair[1].0)
            {
                return Err(StateDecodeError::Invalid);
            }
            let count =
                usize::try_from(u64::decode(reader)?).map_err(|_| StateDecodeError::Limit)?;
            reader.charge_allocation(count.saturating_mul(4))?;
            for _ in 0..count {
                let kind = u32::decode(reader)?;
                if filter
                    .link_scales
                    .binary_search_by_key(&kind, |(k, _)| *k)
                    .is_ok()
                {
                    return Err(StateDecodeError::Invalid);
                }
                filter.refused_links.push(kind);
            }
            if !filter
                .refused_links
                .windows(2)
                .all(|pair| pair[0] < pair[1])
            {
                return Err(StateDecodeError::Invalid);
            }
            if filter.link_scales.is_empty() && filter.refused_links.is_empty() {
                return Err(StateDecodeError::Invalid);
            }
        }
        Ok(filter)
    }
}
