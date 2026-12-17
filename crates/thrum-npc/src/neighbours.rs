//! One neighbour pass for each group, shared by every term that reads a member's neighbours.

use thrum_core::{
    profile::{Number, StateEncode, Vector},
    sim::Executor,
};
use thrum_sim2d::CircleIndex;
use thrum_sim3d::{ColliderIndex, Vector3};

use crate::{NpcError, Tier, TierConfig, TierCounts};

/// What a scene declares for the neighbour pass: how far a member looks and how many it keeps.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Group {
    /// Inclusive distance between centres within which a body is a neighbour.
    pub radius: Number,
    /// Most neighbours a member keeps, nearest first.
    pub count: usize,
}

impl Group {
    fn validate(self) -> Result<(), NpcError> {
        if !self.radius.is_finite() || self.radius < Number::ZERO {
            return Err(NpcError::GroupRadius);
        }
        Ok(())
    }
}

/// One entry of a member's list.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Neighbour {
    /// Which index the neighbour came from: zero for the group's own members, then one for each
    /// layer the group names, in the order it names them.
    pub layer: u16,
    /// The neighbour's slot in that index.
    pub slot: u32,
    /// Squared distance between the member's centre and the neighbour's.
    pub distance_squared: Number,
}

/// The work one gather did, summed over a group's members.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct GatherCounts {
    /// Index queries made, counted at each call to the index: one for each member to each index
    /// the group reads, its own and each layer it names.
    pub queries: u64,
    /// Neighbours returned over every list.
    pub neighbours: u64,
    /// Tree boxes SIM-3D's index examined. None for a 2D level, whose index returns no counts.
    pub boxes_examined: Option<u64>,
    /// Pair tests SIM-3D's index made. None for a 2D level, whose index returns no counts.
    pub pair_tests: Option<u64>,
}

#[derive(Default)]
struct Row {
    slot: u32,
    centre: Vector3,
    plane: Vector,
    cap: usize,
    skip: bool,
    list: Vec<Neighbour>,
    found3: Vec<thrum_sim3d::Neighbor>,
    found2: Vec<(Number, u32)>,
    /// Queries made to each index the group reads, its own first.
    queries: Vec<u64>,
    boxes_examined: usize,
    pair_tests: usize,
    error: Option<NpcError>,
}

/// Squared distances are never negative, so their bits order as the numbers do.
fn order(entry: &Neighbour) -> (u32, u16, u32) {
    (entry.distance_squared.to_bits(), entry.layer, entry.slot)
}

impl Row {
    fn begin(&mut self, indexes: usize) {
        self.list.clear();
        self.error = None;
        self.queries.clear();
        self.queries.resize(indexes, 0);
        self.boxes_examined = 0;
        self.pair_tests = 0;
    }

    /// Merge the layers' answers into one order and cut it to the count. A group that names no
    /// layer keeps its own index's order, which is already this one.
    fn merge(&mut self, cap: usize, layers: usize) {
        if layers > 0 {
            self.list.sort_unstable_by_key(order);
            self.list.truncate(cap);
        }
    }

    fn gather_3d(&mut self, group: Group, own: &ColliderIndex, layers: &[&ColliderIndex]) {
        self.begin(layers.len() + 1);
        if self.skip || self.cap == 0 {
            return;
        }
        let cap = self.cap;
        for (layer, index) in std::iter::once(own)
            .chain(layers.iter().copied())
            .enumerate()
        {
            // Counted beside the call, so a second query for a row would show in the sums.
            self.queries[layer] += 1;
            let leave_out = (layer == 0).then_some(self.slot);
            match index.nearest(self.centre, group.radius, cap, leave_out, &mut self.found3) {
                Ok(counts) => {
                    self.boxes_examined += counts.boxes_examined;
                    self.pair_tests += counts.pair_tests;
                    let layer = u16::try_from(layer).unwrap_or(u16::MAX);
                    self.list.extend(self.found3.iter().map(|found| Neighbour {
                        layer,
                        slot: found.slot,
                        distance_squared: found.distance_squared,
                    }));
                }
                Err(error) => {
                    self.error = Some(NpcError::Member(error));
                    return;
                }
            }
        }
        self.merge(cap, layers.len());
    }

    fn gather_2d(&mut self, group: Group, own: &CircleIndex, layers: &[&CircleIndex]) {
        self.begin(layers.len() + 1);
        if self.skip || self.cap == 0 {
            return;
        }
        let cap = self.cap;
        for (layer, index) in std::iter::once(own)
            .chain(layers.iter().copied())
            .enumerate()
        {
            self.queries[layer] += 1;
            // The hashed grid cannot leave the member out, so ask its own index for one more
            // and drop it here. The member lies at distance zero, so it is within the first
            // count + 1 unless more than count bodies at distance zero precede it by slot, when
            // the cut removes it anyway. It is in no other layer's index.
            let own_index = layer == 0;
            let asked = cap.saturating_add(usize::from(own_index));
            if let Err(error) = index.nearest(self.plane, group.radius, asked, &mut self.found2) {
                self.error = Some(NpcError::Member2d(error));
                return;
            }
            let slot = self.slot;
            let layer = u16::try_from(layer).unwrap_or(u16::MAX);
            self.list.extend(
                self.found2
                    .iter()
                    .filter(|&&(_, found)| !own_index || found != slot)
                    .take(cap)
                    .map(|&(distance_squared, slot)| Neighbour {
                        layer,
                        slot,
                        distance_squared,
                    }),
            );
        }
        self.merge(cap, layers.len());
    }
}

/// Reusable lists and scratch for one group's neighbour pass.
///
/// Each member makes exactly one query to its level's index, and the lists hold the nearest
/// first by squared distance between centres, equal distances by ascending slot, cut to the
/// group's count and leaving out the member itself. Every member's query reads only the index
/// and writes only its own row, so the answer is the same with one worker and with many.
///
/// A group may also name other layers of bodies, each in an index of its own. Each member then
/// makes one query to each, and the answers merge into one list: nearest first by squared
/// distance, equal distances by the order the group named the layers in, then by ascending slot,
/// cut to the count. A body on a layer the group did not name is in no list.
#[derive(Default)]
pub struct NeighbourPass {
    rows: Vec<Row>,
    layer_queries: Vec<u64>,
}

impl NeighbourPass {
    /// Gather every member's list from SIM-3D's index of the group's bodies.
    ///
    /// `members` gives each member's slot in `index` and its centre.
    ///
    /// # Errors
    /// Refuses an invalid group, or the first member whose query the index refused.
    pub fn gather_3d(
        &mut self,
        group: Group,
        index: &ColliderIndex,
        members: &[(u32, Vector3)],
        executor: Executor,
    ) -> Result<GatherCounts, NpcError> {
        self.gather_3d_layers(group, index, &[], members, executor)
    }

    /// Gather every member's list from SIM-3D's index of the group's own bodies and from the
    /// index of each layer the group names, in the order it names them.
    ///
    /// # Errors
    /// Refuses an invalid group, or the first member whose query an index refused.
    pub fn gather_3d_layers(
        &mut self,
        group: Group,
        index: &ColliderIndex,
        layers: &[&ColliderIndex],
        members: &[(u32, Vector3)],
        executor: Executor,
    ) -> Result<GatherCounts, NpcError> {
        group.validate()?;
        self.prepare(members.len());
        for (row, &(slot, centre)) in self.rows.iter_mut().zip(members) {
            row.slot = slot;
            row.centre = centre;
            row.cap = group.count;
            row.skip = false;
        }
        executor.for_each_query_row(&mut self.rows, |row| row.gather_3d(group, index, layers));
        let mut counts = self.sum(layers.len())?;
        counts.boxes_examined = Some(self.rows.iter().map(|row| row.boxes_examined as u64).sum());
        counts.pair_tests = Some(self.rows.iter().map(|row| row.pair_tests as u64).sum());
        Ok(counts)
    }

    /// Tier-aware 3D neighbour gather: cuts each member's list to its tier's neighbour cap,
    /// skips [`Tier::Dormant`] members (empty list, zero queries), and records per-tier query
    /// counts in `tier_counts`.
    ///
    /// # Errors
    /// Refuses an invalid group, mismatched `tiers.len()`, or a refused index query.
    pub fn gather_3d_tiered(
        &mut self,
        group: Group,
        indexes: (&ColliderIndex, &[&ColliderIndex]),
        members: &[(u32, Vector3)],
        tiered: (&[Tier], &TierConfig, &mut TierCounts),
        executor: Executor,
    ) -> Result<GatherCounts, NpcError> {
        let (index, layers) = indexes;
        let (tiers, config, tier_counts) = tiered;
        group.validate()?;
        if tiers.len() != members.len() {
            return Err(NpcError::Tiers);
        }
        self.prepare(members.len());
        for ((row, &(slot, centre)), &tier) in self.rows.iter_mut().zip(members).zip(tiers) {
            row.slot = slot;
            row.centre = centre;
            row.cap = config.neighbour_count(tier, group.count);
            row.skip = tier == Tier::Dormant;
        }
        executor.for_each_query_row(&mut self.rows, |row| row.gather_3d(group, index, layers));
        let mut counts = self.sum(layers.len())?;
        counts.boxes_examined = Some(self.rows.iter().map(|row| row.boxes_examined as u64).sum());
        counts.pair_tests = Some(self.rows.iter().map(|row| row.pair_tests as u64).sum());
        for (row, &tier) in self.rows.iter().zip(tiers) {
            if !row.skip && row.cap > 0 {
                tier_counts.neighbours[tier.index()] += 1;
            }
        }
        Ok(counts)
    }

    /// Gather every member's list from SIM-2D's index of the group's bodies.
    ///
    /// `members` gives each member's slot in `index` and its centre. SIM-2D's index returns no
    /// counts of its work, so the answer claims none.
    ///
    /// # Errors
    /// Refuses an invalid group, or the first member whose query the index refused.
    pub fn gather_2d(
        &mut self,
        group: Group,
        index: &CircleIndex,
        members: &[(u32, Vector)],
        executor: Executor,
    ) -> Result<GatherCounts, NpcError> {
        self.gather_2d_layers(group, index, &[], members, executor)
    }

    /// Gather every member's list from SIM-2D's index of the group's own bodies and from the
    /// index of each layer the group names, in the order it names them.
    ///
    /// # Errors
    /// Refuses an invalid group, or the first member whose query an index refused.
    pub fn gather_2d_layers(
        &mut self,
        group: Group,
        index: &CircleIndex,
        layers: &[&CircleIndex],
        members: &[(u32, Vector)],
        executor: Executor,
    ) -> Result<GatherCounts, NpcError> {
        group.validate()?;
        self.prepare(members.len());
        for (row, &(slot, plane)) in self.rows.iter_mut().zip(members) {
            row.slot = slot;
            row.plane = plane;
            row.cap = group.count;
            row.skip = false;
        }
        executor.for_each_query_row(&mut self.rows, |row| row.gather_2d(group, index, layers));
        self.sum(layers.len())
    }

    /// Tier-aware 2D neighbour gather: cuts each member's list to its tier's neighbour cap,
    /// skips [`Tier::Dormant`] members (empty list, zero queries), and records per-tier query
    /// counts in `tier_counts`.
    ///
    /// # Errors
    /// Refuses an invalid group, mismatched `tiers.len()`, or a refused index query.
    pub fn gather_2d_tiered(
        &mut self,
        group: Group,
        indexes: (&CircleIndex, &[&CircleIndex]),
        members: &[(u32, Vector)],
        tiered: (&[Tier], &TierConfig, &mut TierCounts),
        executor: Executor,
    ) -> Result<GatherCounts, NpcError> {
        let (index, layers) = indexes;
        let (tiers, config, tier_counts) = tiered;
        group.validate()?;
        if tiers.len() != members.len() {
            return Err(NpcError::Tiers);
        }
        self.prepare(members.len());
        for ((row, &(slot, plane)), &tier) in self.rows.iter_mut().zip(members).zip(tiers) {
            row.slot = slot;
            row.plane = plane;
            row.cap = config.neighbour_count(tier, group.count);
            row.skip = tier == Tier::Dormant;
        }
        executor.for_each_query_row(&mut self.rows, |row| row.gather_2d(group, index, layers));
        let counts = self.sum(layers.len())?;
        for (row, &tier) in self.rows.iter().zip(tiers) {
            if !row.skip && row.cap > 0 {
                tier_counts.neighbours[tier.index()] += 1;
            }
        }
        Ok(counts)
    }

    /// Members in the last gather.
    pub fn len(&self) -> usize {
        self.rows.len()
    }

    /// Whether the last gather had no members.
    pub fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }

    /// The list of the member at this position in the last gather's member slice.
    ///
    /// # Panics
    /// If the position is not a member of the last gather.
    pub fn list(&self, member: usize) -> &[Neighbour] {
        &self.rows[member].list
    }

    fn prepare(&mut self, members: usize) {
        self.rows.truncate(members);
        self.rows.resize_with(members, Row::default);
    }

    /// Queries the last gather made to each index the group reads, its own first, summed over
    /// the members.
    pub fn layer_queries(&self) -> &[u64] {
        &self.layer_queries
    }

    fn sum(&mut self, layers: usize) -> Result<GatherCounts, NpcError> {
        if let Some(error) = self.rows.iter().find_map(|row| row.error) {
            return Err(error);
        }
        self.layer_queries.clear();
        self.layer_queries.resize(layers + 1, 0);
        for row in &self.rows {
            for (sum, queries) in self.layer_queries.iter_mut().zip(&row.queries) {
                *sum += queries;
            }
        }
        Ok(GatherCounts {
            queries: self.layer_queries.iter().sum(),
            neighbours: self.rows.iter().map(|row| row.list.len() as u64).sum(),
            boxes_examined: None,
            pair_tests: None,
        })
    }
}
