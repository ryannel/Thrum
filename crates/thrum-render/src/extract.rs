//! Reused CPU render columns derived from a committed simulation tick. These
//! presentation copies never become a second world authority.

use std::sync::atomic::{AtomicU64, Ordering};

use glam::{Mat3, Quat};

pub use crate::abi::Basis;

/// Identity of the committed world endpoint used for one extraction.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct SourceTick {
    /// World generation; a restart invalidates all prior samples.
    pub epoch: u128,
    /// Complete committed simulation tick.
    pub tick: u64,
    /// Replay branch generation; restore invalidates prior pose history.
    pub timeline: u64,
}

/// Counts of accepted and degraded presentation samples for one extraction.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct ExtractReport {
    /// Visual instances copied into the frame.
    pub accepted: usize,
    /// Samples dropped because the configured frame capacity was reached.
    pub dropped_capacity: usize,
    /// Samples dropped because their position cannot be represented relative to the view origin.
    pub dropped_invalid: usize,
    /// Repeated physical slots dropped after the first sample.
    pub dropped_duplicate: usize,
    /// Instances matched to the immediately preceding tick and visual revision.
    pub history_reused: usize,
}

/// One visible row: what a physical slot draws, and where.
///
/// ```
/// use thrum_render::extract::RenderRow;
///
/// let half_turn_about_y = [0.0, 1.0, 0.0, 0.0];
/// let twice_as_tall = [1.0, 2.0, 1.0];
/// let row = RenderRow::new(0, 1, 7, [2.0, 0.5, -3.0], 0)
///     .with_turn(half_turn_about_y, twice_as_tall)
///     .with_mesh(4);
/// assert_eq!(row.basis, Some([[-1.0, 0.0, 0.0], [0.0, 2.0, 0.0], [0.0, 0.0, -1.0]]));
/// ```
#[derive(Clone, Copy, Debug, PartialEq)]
#[non_exhaustive]
pub struct RenderRow {
    /// Physical world slot.
    pub slot: u32,
    /// Generation of the entity in that slot; a new one starts without history.
    pub generation: u64,
    /// Stable identity of the entity.
    pub id: u128,
    /// World position.
    pub position: [f64; 3],
    /// Row of the scene's material table.
    pub material: u64,
    /// Orientation and scale, or `None` for the slot's prepared basis. Give every
    /// row that may use a slot a basis, or none of them: a row without one
    /// leaves the slot's last basis in place.
    ///
    /// A basis with no thickness has no normals to light, so a row scaled to
    /// under a millionth along any axis is hidden and is not counted as
    /// dropped. Give a flat thing, such as a blob shadow, a little height.
    pub basis: Option<Basis>,
    /// Index of an authored or [added](crate::synthetic::mesh_rows::MeshRows::add)
    /// mesh, or `None` for the mesh the slot was prepared with.
    pub mesh: Option<u32>,
    /// The entity jumped here: present this pose at once, without blending from
    /// the tick before. Temporal reconstruction still takes it for the same
    /// thing in motion; raise [`generation`](Self::generation) as well when
    /// nothing of the old place should follow it.
    pub cut: bool,
    /// Where the row stood one tick before, when the caller has it.
    pub previous: Option<RowPose>,
    /// See [`with_normals`](Self::with_normals).
    pub normals: Option<Basis>,
    /// See [`without_shadow`](Self::without_shadow).
    pub casts_shadow: bool,
}

/// Where a row stands: its world position, and its orientation and scale if it has its own.
pub type RowPose = ([f64; 3], Option<Basis>);

impl RenderRow {
    /// A row at `position` that keeps its slot's prepared basis and mesh.
    #[must_use]
    pub fn new(slot: u32, generation: u64, id: u128, position: [f64; 3], material: u64) -> Self {
        Self {
            slot,
            generation,
            id,
            position,
            material,
            basis: None,
            mesh: None,
            cut: false,
            previous: None,
            normals: None,
            casts_shadow: true,
        }
    }

    /// The same row, turned and scaled.
    #[must_use]
    pub fn with_basis(mut self, basis: Basis) -> Self {
        self.basis = Some(basis);
        self
    }

    /// The same row, turned by the quaternion `[x, y, z, w]` and scaled along
    /// its own axes.
    #[must_use]
    pub fn with_turn(self, rotation: [f32; 4], scale: [f32; 3]) -> Self {
        let turn = Mat3::from_quat(Quat::from_array(rotation).normalize());
        self.with_basis((turn * Mat3::from_diagonal(scale.into())).to_cols_array_2d())
    }

    /// The same row, drawing the authored mesh at `index`.
    #[must_use]
    pub fn with_mesh(mut self, index: u32) -> Self {
        self.mesh = Some(index);
        self
    }

    /// The same row, jumping to its pose when `cut` is true.
    #[must_use]
    pub fn with_cut(mut self, cut: bool) -> Self {
        self.cut = cut;
        self
    }

    /// The same row, coming from this pose of the tick before.
    ///
    /// Without it the row blends from its last extraction, and stands still when that was not the
    /// tick before: a game whose pictures can cover two ticks gives the pose. Give it in the
    /// extraction's own origin, which must not have moved since.
    ///
    /// ```
    /// use thrum_render::extract::{RenderExtractor, RenderRow, SourceTick};
    ///
    /// let mut rows = RenderExtractor::new(8, 8);
    /// let source = SourceTick { epoch: 1, tick: 40, timeline: 0 };
    /// rows.extract(source, [0.0; 3], |sink| {
    ///     let row = RenderRow::new(0, 1, 7, [2.0, 0.0, 0.0], 0);
    ///     sink.push_row(row.with_previous([1.0, 0.0, 0.0], None));
    /// });
    /// assert_eq!(rows.frame().previous()[0], [1.0, 0.0, 0.0]);
    /// ```
    #[must_use]
    pub fn with_previous(mut self, position: [f64; 3], basis: Option<Basis>) -> Self {
        self.previous = Some((position, basis));
        self
    }

    /// The same row, shaded as if it had this basis: for a thing squeezed towards the eye, whose
    /// faces keep the way they look. Only a row that a picture
    /// [places](crate::synthetic::PictureRows::place) takes it.
    #[must_use]
    pub fn with_normals(mut self, basis: Basis) -> Self {
        self.normals = Some(basis);
        self
    }

    /// The same row, with no shadow and in no ray that others cast: for a thing in front of the
    /// eye, which is not where it seems to be. Only a row that a picture
    /// [places](crate::synthetic::PictureRows::place) takes it.
    ///
    /// ```
    /// use thrum_render::extract::RenderRow;
    /// let held = RenderRow::new(0, 1, 7, [0.1, 1.5, -0.2], 0).without_shadow();
    /// assert!(!held.casts_shadow);
    /// ```
    #[must_use]
    pub fn without_shadow(mut self) -> Self {
        self.casts_shadow = false;
        self
    }

    /// The position relative to `origin`, or `None` outside the range the GPU
    /// can place. Each axis uses its matching origin, before one deliberate
    /// rounding from `f64` to `f32`.
    pub(crate) fn relative_to(&self, origin: [f64; 3]) -> Option<[f32; 3]> {
        relative(self.position, origin)
    }

    /// The pose a tick before that the row brings with it, unless it jumped.
    fn brought(&self, origin: [f64; 3]) -> Option<PriorPose> {
        let (position, basis) = self.previous.filter(|_| !self.cut)?;
        Some((relative(position, origin)?, basis))
    }
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "finite view-origin-relative f64 positions intentionally round once into the f32 GPU domain"
)]
fn relative(position: [f64; 3], origin: [f64; 3]) -> Option<[f32; 3]> {
    let relative: [f64; 3] = std::array::from_fn(|axis| position[axis] - origin[axis]);
    relative
        .iter()
        .all(|value| value.is_finite() && value.abs() <= 1e6)
        .then(|| relative.map(|value| value as f32))
}

/// How one frame of columns was derived, so a consumer that applied the frame
/// before it visits only what changed.
#[derive(Default)]
struct Changes {
    /// Unique name of this frame's contents; zero before the first extraction.
    stamp: u64,
    /// The frame this one was patched from, or `None` after a full extraction.
    base: Option<u64>,
    /// Slots whose row may differ from the base frame, each once.
    slots: Vec<u32>,
    /// The frame that last listed each slot, by stamp.
    listed: Vec<u64>,
    /// Slots whose row still blends or has no history, and so differs from
    /// itself once the next tick settles. Only a patched frame keeps the list.
    unsettled: Vec<u32>,
}

/// Structure-of-arrays CPU frame. The current/previous positions and visual
/// revisions have the same index as each stable identity. Borrowing this frame
/// prevents the extractor from overwriting it during another extraction.
pub struct RenderColumns {
    source: Option<SourceTick>,
    origin: [f64; 3],
    previous_origin: [f64; 3],
    ids: Vec<u128>,
    slots: Vec<u32>,
    current: Vec<[f32; 3]>,
    previous: Vec<[f32; 3]>,
    visuals: Vec<u64>,
    history_valid: Vec<bool>,
    basis: Vec<Option<Basis>>,
    previous_basis: Vec<Option<Basis>>,
    meshes: Vec<Option<u32>>,
    index: Vec<Option<(u64, usize)>>,
    changes: Changes,
}

impl RenderColumns {
    fn with_capacity(slot_capacity: usize, visual_capacity: usize) -> Self {
        Self {
            source: None,
            origin: [0.0; 3],
            previous_origin: [0.0; 3],
            ids: Vec::with_capacity(visual_capacity),
            slots: Vec::with_capacity(visual_capacity),
            current: Vec::with_capacity(visual_capacity),
            previous: Vec::with_capacity(visual_capacity),
            visuals: Vec::with_capacity(visual_capacity),
            history_valid: Vec::with_capacity(visual_capacity),
            basis: Vec::with_capacity(visual_capacity),
            previous_basis: Vec::with_capacity(visual_capacity),
            meshes: Vec::with_capacity(visual_capacity),
            index: vec![None; slot_capacity],
            changes: Changes {
                slots: Vec::with_capacity(slot_capacity),
                listed: vec![0; slot_capacity],
                unsettled: Vec::with_capacity(visual_capacity),
                ..Changes::default()
            },
        }
    }

    fn clear_rows(&mut self) {
        self.ids.clear();
        self.slots.clear();
        self.current.clear();
        self.previous.clear();
        self.visuals.clear();
        self.history_valid.clear();
        self.basis.clear();
        self.previous_basis.clear();
        self.meshes.clear();
    }

    fn clear(&mut self, source: SourceTick, origin: [f64; 3], previous_origin: [f64; 3]) {
        self.source = Some(source);
        self.origin = origin;
        self.previous_origin = previous_origin;
        self.clear_rows();
        self.index.fill(None);
        self.changes.stamp = next_stamp();
        self.changes.base = None;
        self.changes.slots.clear();
        self.changes.unsettled.clear();
    }

    /// Append `row` at `current` for a slot that holds none.
    fn append(&mut self, row: &RenderRow, current: [f32; 3], prior: Option<PriorPose>) {
        let index = self.len();
        self.index[row.slot as usize] = Some((row.generation, index));
        self.ids.push(row.id);
        self.slots.push(row.slot);
        self.current.push(current);
        self.previous
            .push(prior.map_or(current, |(position, _)| position));
        self.visuals.push(row.material);
        self.history_valid.push(prior.is_some());
        self.basis.push(row.basis);
        self.previous_basis
            .push(prior.map_or(row.basis, |(_, basis)| basis));
        self.meshes.push(row.mesh);
    }

    /// Remember a row that the next tick has to settle even if nothing sets it.
    fn note_unsettled(&mut self, row: usize) {
        if !self.history_valid[row]
            || self.previous[row][..] != self.current[row][..]
            || self.previous_basis[row] != self.basis[row]
        {
            self.changes.unsettled.push(self.slots[row]);
        }
    }

    /// Take a slot's row out, and return whether there was one.
    fn take_out(&mut self, slot: usize) -> bool {
        let Some((_, row)) = self.index[slot].take() else {
            return false;
        };
        self.ids.swap_remove(row);
        self.slots.swap_remove(row);
        self.current.swap_remove(row);
        self.previous.swap_remove(row);
        self.visuals.swap_remove(row);
        self.history_valid.swap_remove(row);
        self.basis.swap_remove(row);
        self.previous_basis.swap_remove(row);
        self.meshes.swap_remove(row);
        if let Some(&moved) = self.slots.get(row)
            && let Some((_, index)) = &mut self.index[moved as usize]
        {
            *index = row;
        }
        true
    }

    /// Copy one row of `from`, with its generation, onto the end.
    fn copy_row(&mut self, from: &Self, row: usize) {
        self.ids.push(from.ids[row]);
        self.slots.push(from.slots[row]);
        self.current.push(from.current[row]);
        self.previous.push(from.previous[row]);
        self.visuals.push(from.visuals[row]);
        self.history_valid.push(from.history_valid[row]);
        self.basis.push(from.basis[row]);
        self.previous_basis.push(from.previous_basis[row]);
        self.meshes.push(from.meshes[row]);
    }

    /// Committed source of these columns, or `None` before the first extraction.
    pub fn source(&self) -> Option<SourceTick> {
        self.source
    }

    /// View origin used to convert current world positions to f32.
    pub fn origin(&self) -> [f64; 3] {
        self.origin
    }

    /// View origin for valid previous positions. Invalid history entries use
    /// current positions and must not be reprojected.
    pub fn previous_origin(&self) -> [f64; 3] {
        self.previous_origin
    }

    /// Number of visual instances in this frame.
    pub fn len(&self) -> usize {
        self.ids.len()
    }

    /// Whether this frame contains no visual instances.
    pub fn is_empty(&self) -> bool {
        self.ids.is_empty()
    }

    /// Stable identities; never infer identity from row order.
    pub fn ids(&self) -> &[u128] {
        &self.ids
    }

    /// Physical world slots aligned with the visual rows.
    pub fn slots(&self) -> &[u32] {
        &self.slots
    }

    /// Generation of a visible physical slot, retained in the extraction index.
    pub fn generation_at_slot(&self, slot: usize) -> Option<u64> {
        self.index.get(slot)?.map(|(generation, _)| generation)
    }

    /// Whether this extraction retained a visible row at a physical slot.
    pub fn contains_slot(&self, slot: usize) -> bool {
        self.index.get(slot).is_some_and(Option::is_some)
    }

    /// The row a physical slot holds.
    pub(crate) fn row_at_slot(&self, slot: usize) -> Option<usize> {
        self.index.get(slot)?.map(|(_, row)| row)
    }

    /// Current origin-relative world positions.
    pub fn current(&self) -> &[[f32; 3]] {
        &self.current
    }

    /// Previous origin-relative positions where history is valid; otherwise current.
    pub fn previous(&self) -> &[[f32; 3]] {
        &self.previous
    }

    /// Visual source revisions aligned with the positions.
    pub fn visuals(&self) -> &[u64] {
        &self.visuals
    }

    /// Orientation and scale of each row that set one.
    pub fn basis(&self) -> &[Option<Basis>] {
        &self.basis
    }

    /// Previous orientation and scale where history is valid; otherwise current.
    pub fn previous_basis(&self) -> &[Option<Basis>] {
        &self.previous_basis
    }

    /// Authored mesh of each row that chose one.
    pub fn meshes(&self) -> &[Option<u32>] {
        &self.meshes
    }

    /// Validity of each previous-position sample.
    pub fn history_valid(&self) -> &[bool] {
        &self.history_valid
    }

    /// Unique name of this frame's contents.
    pub(crate) fn stamp(&self) -> u64 {
        self.changes.stamp
    }

    /// The slots whose row may differ from the frame named `base`, or `None`
    /// when this frame was not patched from it.
    pub(crate) fn changed_since(&self, base: u64) -> Option<&[u32]> {
        (self.changes.base == Some(base)).then_some(&self.changes.slots)
    }
}

/// A row's position on the tick before, and its basis if it set one.
type PriorPose = ([f32; 3], Option<Basis>);

fn next_stamp() -> u64 {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    NEXT.fetch_add(1, Ordering::Relaxed)
}

/// Two reusable CPU frames: one committed read frame and one staging frame.
/// This first A2 path is synchronous; leased async packets and GPU resource
/// retirement remain separate construction work.
pub struct RenderExtractor {
    capacity: usize,
    front: RenderColumns,
    /// The staging frame of a full extraction. A patch works on the front frame
    /// and keeps the rows it overwrites here, to put back if it is refused.
    back: RenderColumns,
    /// Generation of each row a patch kept in `back`.
    kept_generations: Vec<u64>,
    dropped_capacity: bool,
}

impl RenderExtractor {
    /// Reserve physical slot lookup and retained visual rows separately.
    pub fn new(slot_capacity: usize, visual_capacity: usize) -> Self {
        Self {
            capacity: visual_capacity,
            front: RenderColumns::with_capacity(slot_capacity, visual_capacity),
            back: RenderColumns::with_capacity(slot_capacity, visual_capacity),
            kept_generations: Vec::with_capacity(visual_capacity),
            dropped_capacity: false,
        }
    }

    /// Latest complete CPU render frame.
    pub fn frame(&self) -> &RenderColumns {
        &self.front
    }

    /// Invalidate prior-pose matching after a visual generation changes.
    /// The next extraction rebuilds current columns without adjacent history,
    /// even if the world tick and per-row visual selectors are unchanged.
    pub fn invalidate_history(&mut self) {
        self.front.source = None;
    }

    /// Copy visual samples from one committed tick and publish them together.
    /// Presentation overflow or invalid coordinates drop samples and count them.
    /// The caller supplies the authoritative world visit and cannot mutate the
    /// world while it is borrowed for this extraction.
    pub fn extract(
        &mut self,
        source: SourceTick,
        origin: [f64; 3],
        gather: impl FnOnce(&mut RenderSink<'_>),
    ) -> ExtractReport {
        let same_source = self.front.source == Some(source);
        let adjacent = self.front.source.is_some_and(|previous| {
            previous.epoch == source.epoch
                && previous.timeline == source.timeline
                && previous.tick.checked_add(1) == Some(source.tick)
        });
        self.back.clear(
            source,
            origin,
            if same_source {
                self.front.previous_origin
            } else if adjacent {
                self.front.origin
            } else {
                origin
            },
        );
        let mut sink = RenderSink {
            previous: &self.front,
            staging: &mut self.back,
            origin,
            adjacent,
            same_source,
            capacity: self.capacity,
            report: ExtractReport::default(),
        };
        gather(&mut sink);
        let report = sink.report;
        std::mem::swap(&mut self.front, &mut self.back);
        self.dropped_capacity = report.dropped_capacity != 0;
        report
    }

    /// Reuse the current visual table when an adjacent page names that exact
    /// endpoint as its source. The changed writer visits only endpoint changes,
    /// and a row it leaves alone costs nothing once it has settled;
    /// full reconstruction handles skipped pages, replay and origin changes.
    pub fn extract_adaptive(
        &mut self,
        source: SourceTick,
        source_endpoint: Option<SourceTick>,
        origin: [f64; 3],
        full: impl FnOnce(&mut RenderSink<'_>),
        changed: impl FnOnce(&mut RenderPatchSink<'_>),
    ) -> ExtractReport {
        let can_patch = !self.dropped_capacity
            && self.front.source == source_endpoint
            && self.front.source.is_some_and(|previous| {
                previous.epoch == source.epoch
                    && previous.timeline == source.timeline
                    && previous.tick.checked_add(1) == Some(source.tick)
            })
            && self
                .front
                .origin
                .iter()
                .zip(origin)
                .all(|(previous, current)| previous.to_bits() == current.to_bits());
        if !can_patch {
            return self.extract(source, origin, full);
        }
        if self.front.changes.base.is_none() {
            for row in 0..self.front.len() {
                self.front.note_unsettled(row);
            }
        }
        // Rows the patch overwrites are kept until every admission succeeds. If
        // a new low slot meets a full table before a high slot retires, the
        // complete page must choose its rows in physical slot order.
        self.back.clear_rows();
        self.kept_generations.clear();
        let changes = &mut self.front.changes;
        changes.base = Some(changes.stamp);
        changes.stamp = next_stamp();
        changes.slots.clear();
        let mut sink = RenderPatchSink {
            frame: &mut self.front,
            kept: &mut self.back,
            kept_generations: &mut self.kept_generations,
            origin,
            capacity: self.capacity,
            report: ExtractReport::default(),
        };
        sink.settle();
        changed(&mut sink);
        let mut report = sink.report;
        if report.dropped_capacity != 0 {
            sink.put_back();
            return self.extract(source, origin, full);
        }
        report.accepted = self.front.len();
        report.history_reused = self.front.len() - self.front.finish_patch();
        self.front.previous_origin = self.front.origin;
        self.front.source = Some(source);
        self.dropped_capacity = false;
        report
    }
}

impl RenderColumns {
    /// List what the next tick has to settle, and count rows without history.
    fn finish_patch(&mut self) -> usize {
        let mut without_history = 0;
        self.changes.unsettled.clear();
        for index in 0..self.changes.slots.len() {
            let slot = self.changes.slots[index];
            if let Some(row) = self.row_at_slot(slot as usize) {
                without_history += usize::from(!self.history_valid[row]);
                self.note_unsettled(row);
            }
        }
        without_history
    }
}

/// Restricted writer for one render extraction. It only copies presentation
/// fields; it cannot modify authoritative simulation state.
pub struct RenderSink<'a> {
    previous: &'a RenderColumns,
    staging: &'a mut RenderColumns,
    origin: [f64; 3],
    adjacent: bool,
    same_source: bool,
    capacity: usize,
    report: ExtractReport,
}

impl RenderSink<'_> {
    /// Append one visible entity at a position. A new `visual` cuts its motion.
    /// Returns whether it was retained.
    pub fn push(
        &mut self,
        slot: u32,
        generation: u64,
        id: u128,
        position: [f64; 3],
        visual: u64,
    ) -> bool {
        let row = RenderRow::new(slot, generation, id, position, visual);
        let same_visual = self.previous.visual_at(slot) == Some(visual);
        self.push_row(row.with_cut(!same_visual))
    }

    /// Append one visible entity with its orientation and scale. It turns and
    /// scales between ticks as smoothly as it moves, and a new `visual` does
    /// not cut its motion. For a jump, push a row [cut](RenderRow::with_cut).
    pub fn push_placed(
        &mut self,
        slot: u32,
        generation: u64,
        id: u128,
        position: [f64; 3],
        basis: Basis,
        visual: u64,
    ) -> bool {
        self.push_row(RenderRow::new(slot, generation, id, position, visual).with_basis(basis))
    }

    /// Append one visible row. Returns whether it was retained. Its material and
    /// mesh may change from tick to tick without cutting its motion, where
    /// [`push`](Self::push) cuts it for a new material: say so here with
    /// [`RenderRow::with_cut`].
    pub fn push_row(&mut self, row: RenderRow) -> bool {
        if self.staging.len() == self.capacity {
            self.report.dropped_capacity += 1;
            return false;
        }
        let slot = row.slot as usize;
        let Some(current) = row
            .relative_to(self.origin)
            .filter(|_| slot < self.staging.index.len())
        else {
            self.report.dropped_invalid += 1;
            return false;
        };
        if self.staging.index[slot].is_some() {
            self.report.dropped_duplicate += 1;
            return false;
        }
        let previous = self.previous;
        let prior = (!row.cut && (self.adjacent || self.same_source))
            .then(|| previous.index[slot])
            .flatten()
            .filter(|&(generation, old)| {
                generation == row.generation && previous.ids[old] == row.id
            })
            .map(|(_, old)| old)
            .filter(|&old| !self.same_source || previous.history_valid[old])
            .map(|old| {
                if self.same_source {
                    (previous.previous[old], previous.previous_basis[old])
                } else {
                    (previous.current[old], previous.basis[old])
                }
            });
        let prior = row.brought(self.staging.previous_origin).or(prior);
        self.report.accepted += 1;
        self.report.history_reused += usize::from(prior.is_some());
        self.staging.append(&row, current, prior);
        true
    }
}

impl RenderColumns {
    fn visual_at(&self, slot: u32) -> Option<u64> {
        self.row_at_slot(slot as usize).map(|row| self.visuals[row])
    }
}

/// Changed physical slots from an adjacent committed publication. This writer
/// updates a derived visual table and cannot alter the authoritative page.
pub struct RenderPatchSink<'a> {
    frame: &'a mut RenderColumns,
    kept: &'a mut RenderColumns,
    kept_generations: &'a mut Vec<u64>,
    origin: [f64; 3],
    capacity: usize,
    report: ExtractReport,
}

impl RenderPatchSink<'_> {
    /// Replace the visible row at one physical slot. A new `visual` cuts its
    /// motion. An invalid presentation coordinate retires its old row and
    /// increments the drop count.
    pub fn set(
        &mut self,
        slot: u32,
        generation: u64,
        id: u128,
        position: [f64; 3],
        visual: u64,
    ) -> bool {
        let row = RenderRow::new(slot, generation, id, position, visual);
        let same_visual = self.frame.visual_at(slot) == Some(visual);
        self.set_row(row.with_cut(!same_visual))
    }

    /// Replace the visible row at one physical slot, with its orientation and
    /// scale. A row whose basis did not change and that is not set costs nothing.
    pub fn set_placed(
        &mut self,
        slot: u32,
        generation: u64,
        id: u128,
        position: [f64; 3],
        basis: Basis,
        visual: u64,
    ) -> bool {
        self.set_row(RenderRow::new(slot, generation, id, position, visual).with_basis(basis))
    }

    /// Replace the visible row at one physical slot. Returns whether it was
    /// retained. Its material and mesh may change without cutting its motion,
    /// where [`set`](Self::set) cuts it for a new material.
    ///
    /// ```
    /// use thrum_render::extract::{RenderExtractor, RenderRow, SourceTick};
    ///
    /// let at = |tick| SourceTick { epoch: 1, tick, timeline: 0 };
    /// let crate_row = |x| RenderRow::new(0, 1, 7, [x, 0.0, 0.0], 0);
    /// let mut rows = RenderExtractor::new(8, 8);
    /// rows.extract(at(1), [0.0; 3], |sink| {
    ///     sink.push_row(crate_row(0.0));
    /// });
    /// rows.extract_adaptive(at(2), Some(at(1)), [0.0; 3], |_| {}, |changed| {
    ///     changed.set_row(crate_row(0.5));
    /// });
    /// assert_eq!(rows.frame().previous()[0], [0.0, 0.0, 0.0]);
    /// assert_eq!(rows.frame().current()[0], [0.5, 0.0, 0.0]);
    /// ```
    pub fn set_row(&mut self, row: RenderRow) -> bool {
        let slot = row.slot as usize;
        if slot >= self.frame.index.len() {
            self.report.dropped_invalid += 1;
            return false;
        }
        let Some(current) = row.relative_to(self.origin) else {
            self.remove(row.slot);
            self.report.dropped_invalid += 1;
            return false;
        };
        let Some((generation, at)) = self.frame.index[slot] else {
            if self.frame.len() == self.capacity {
                self.report.dropped_capacity += 1;
                return false;
            }
            self.touch(row.slot);
            self.frame.append(&row, current, row.brought(self.origin));
            return true;
        };
        self.touch(row.slot);
        let continues = !row.cut && generation == row.generation && self.frame.ids[at] == row.id;
        let frame = &mut *self.frame;
        frame.index[slot] = Some((row.generation, at));
        frame.ids[at] = row.id;
        frame.current[at] = current;
        frame.visuals[at] = row.material;
        frame.basis[at] = row.basis;
        frame.meshes[at] = row.mesh;
        if !continues {
            frame.previous[at] = current;
            frame.previous_basis[at] = row.basis;
            frame.history_valid[at] = false;
        }
        if let Some((position, basis)) = row.brought(self.origin) {
            frame.previous[at] = position;
            frame.previous_basis[at] = basis;
            frame.history_valid[at] = true;
        }
        true
    }

    /// Retire a missing or nonvisual physical slot, including a slot reused
    /// for an entity without a visual component.
    pub fn remove(&mut self, slot: u32) {
        let Some(entry) = self.frame.index.get(slot as usize) else {
            self.report.dropped_invalid += 1;
            return;
        };
        if entry.is_some() {
            self.touch(slot);
            self.frame.take_out(slot as usize);
        }
    }

    /// Finish the previous tick's motion: a row nobody sets again stands still.
    fn settle(&mut self) {
        for index in 0..self.frame.changes.unsettled.len() {
            let slot = self.frame.changes.unsettled[index];
            self.touch(slot);
            if let Some(row) = self.frame.row_at_slot(slot as usize) {
                self.frame.previous[row] = self.frame.current[row];
                self.frame.previous_basis[row] = self.frame.basis[row];
                self.frame.history_valid[row] = true;
            }
        }
    }

    /// List a slot as changed and keep the row it had, once per patch.
    fn touch(&mut self, slot: u32) {
        let changes = &mut self.frame.changes;
        if std::mem::replace(&mut changes.listed[slot as usize], changes.stamp) == changes.stamp {
            return;
        }
        changes.slots.push(slot);
        if let Some((generation, row)) = self.frame.index[slot as usize] {
            self.kept.copy_row(self.frame, row);
            self.kept_generations.push(generation);
        }
    }

    /// Restore every kept row, so a full extraction still finds the prior tick.
    fn put_back(self) {
        for index in 0..self.frame.changes.slots.len() {
            let slot = self.frame.changes.slots[index];
            self.frame.take_out(slot as usize);
        }
        for (row, &generation) in self.kept_generations.iter().enumerate() {
            let slot = self.kept.slots[row] as usize;
            self.frame.index[slot] = Some((generation, self.frame.len()));
            self.frame.copy_row(self.kept, row);
        }
    }
}
