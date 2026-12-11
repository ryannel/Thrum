//! One neighbour pass for each group, shared by every term that reads a member's neighbours.

use thrum_core::{
    profile::{Number, StateEncode, Vector},
    sim::Executor,
};
use thrum_sim2d::CircleIndex;
use thrum_sim3d::{ColliderIndex, Vector3};

use crate::NpcError;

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
    /// The neighbour's slot in the index the group was gathered from.
    pub slot: u32,
    /// Squared distance between the member's centre and the neighbour's.
    pub distance_squared: Number,
}

/// The work one gather did, summed over a group's members.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct GatherCounts {
    /// Index queries made, counted at each call to the index: one for each member.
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
    list: Vec<Neighbour>,
    found3: Vec<thrum_sim3d::Neighbor>,
    found2: Vec<(Number, u32)>,
    queries: u64,
    boxes_examined: usize,
    pair_tests: usize,
    error: Option<NpcError>,
}

impl Row {
    fn gather_3d(&mut self, group: Group, index: &ColliderIndex) {
        self.list.clear();
        self.error = None;
        self.queries = 0;
        // Counted beside the call, so a second query for a row would show in the sums.
        self.queries += 1;
        match index.nearest(
            self.centre,
            group.radius,
            group.count,
            Some(self.slot),
            &mut self.found3,
        ) {
            Ok(counts) => {
                self.boxes_examined = counts.boxes_examined;
                self.pair_tests = counts.pair_tests;
                self.list.extend(self.found3.iter().map(|found| Neighbour {
                    slot: found.slot,
                    distance_squared: found.distance_squared,
                }));
            }
            Err(error) => self.error = Some(NpcError::Member(error)),
        }
    }

    fn gather_2d(&mut self, group: Group, index: &CircleIndex) {
        self.list.clear();
        self.error = None;
        self.queries = 0;
        // The hashed grid cannot leave the member out, so ask for one more and drop it here.
        // The member lies at distance zero, so it is within the first count + 1 unless more
        // than count bodies at distance zero precede it by slot, when the cut removes it anyway.
        self.queries += 1;
        if let Err(error) = index.nearest(
            self.plane,
            group.radius,
            group.count.saturating_add(1),
            &mut self.found2,
        ) {
            self.error = Some(NpcError::Member2d(error));
            return;
        }
        self.list.extend(
            self.found2
                .iter()
                .filter(|&&(_, slot)| slot != self.slot)
                .take(group.count)
                .map(|&(distance_squared, slot)| Neighbour {
                    slot,
                    distance_squared,
                }),
        );
    }
}

/// Reusable lists and scratch for one group's neighbour pass.
///
/// Each member makes exactly one query to its level's index, and the lists hold the nearest
/// first by squared distance between centres, equal distances by ascending slot, cut to the
/// group's count and leaving out the member itself. Every member's query reads only the index
/// and writes only its own row, so the answer is the same with one worker and with many.
#[derive(Default)]
pub struct NeighbourPass {
    rows: Vec<Row>,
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
        group.validate()?;
        self.prepare(members.len());
        for (row, &(slot, centre)) in self.rows.iter_mut().zip(members) {
            row.slot = slot;
            row.centre = centre;
        }
        executor.for_each_query_row(&mut self.rows, |row| row.gather_3d(group, index));
        let mut counts = self.sum()?;
        counts.boxes_examined = Some(self.rows.iter().map(|row| row.boxes_examined as u64).sum());
        counts.pair_tests = Some(self.rows.iter().map(|row| row.pair_tests as u64).sum());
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
        group.validate()?;
        self.prepare(members.len());
        for (row, &(slot, plane)) in self.rows.iter_mut().zip(members) {
            row.slot = slot;
            row.plane = plane;
        }
        executor.for_each_query_row(&mut self.rows, |row| row.gather_2d(group, index));
        self.sum()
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

    fn sum(&self) -> Result<GatherCounts, NpcError> {
        if let Some(error) = self.rows.iter().find_map(|row| row.error) {
            return Err(error);
        }
        Ok(GatherCounts {
            queries: self.rows.iter().map(|row| row.queries).sum(),
            neighbours: self.rows.iter().map(|row| row.list.len() as u64).sum(),
            boxes_examined: None,
            pair_tests: None,
        })
    }
}
