//! What the Sun's maps keep from one picture to the next, and what of them a picture draws again.
//!
//! A map is drawn from where its raster stands and from what casts into it. The raster stays put
//! while the camera and the Sun move within a step of its lattice, so most pictures find it where
//! it was. They draw again only the patch where a caster came, went or moved far enough to see.
//! "Far enough" is a share of the map's own texel, so a coarse far map follows a slow body once in
//! many pictures and a fine near one at every step.
//!
//! What a pass drew is known only once its commands are submitted. A recording that never was
//! leaves the maps it meant to draw unknown, and the next one draws them whole.

use glam::{Mat4, Vec3, Vec4};

use super::super::InstanceRecord;
use super::{CasterBox, MAPS};
use crate::contribution::{CasterChanges, ShadowBounds};

/// Every cascade, the height map, and the near view under water.
pub(in crate::synthetic) const SHEETS: usize = MAPS + 1;
/// The near view under water, which shares the height map's layer.
pub(in crate::synthetic) const REFRACTED: usize = MAPS;

/// How far a caster moves, in texels of a map, before the map is drawn again. A receiver on the
/// caster itself allows a quarter of a texel before it reads its own old depth as a blocker.
const VISIBLE_TEXELS: f32 = 0.2;
/// Texels round a patch, for the outline's shifted drawings and for rounding.
const PATCH_MARGIN: f32 = 2.0;
/// Pictures after which the first map takes up a caster's new level of detail. Each further map
/// waits for one more, so that they do not all do it at once.
const DETAIL_PICTURES: u8 = 20;
/// Past this share of a map, drawing it whole costs less: a clear is cheaper than a load.
const WHOLE_SHARE: f32 = 0.5;

/// A rectangle of a map in clip space.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(in crate::synthetic) struct Patch {
    low: [f32; 2],
    high: [f32; 2],
}

impl Patch {
    pub(in crate::synthetic) const WHOLE: Self = Self {
        low: [-1.0; 2],
        high: [1.0; 2],
    };
    const EMPTY: Self = Self {
        low: [f32::INFINITY; 2],
        high: [f32::NEG_INFINITY; 2],
    };

    fn is_empty(self) -> bool {
        (0..2).any(|axis| self.low[axis] >= self.high[axis])
    }

    fn union(self, other: Self) -> Self {
        Self {
            low: std::array::from_fn(|axis| self.low[axis].min(other.low[axis])),
            high: std::array::from_fn(|axis| self.high[axis].max(other.high[axis])),
        }
    }

    /// The share of the map it covers.
    fn share(self) -> f32 {
        if self.is_empty() {
            return 0.0;
        }
        (0..2)
            .map(|axis| (self.high[axis] - self.low[axis]) / 2.0)
            .product()
    }

    /// Grown to whole texels. The pass empties whole texels, so every caster on one of them has to
    /// be drawn again.
    fn to_texels(self, size: u32) -> Self {
        let size = size as f32;
        let edge =
            |clip: f32, round: fn(f32) -> f32| round((clip * 0.5 + 0.5) * size) / size * 2.0 - 1.0;
        Self {
            low: self.low.map(|clip| edge(clip, f32::floor)),
            high: self.high.map(|clip| edge(clip, f32::ceil)),
        }
    }

    pub(in crate::synthetic) fn corners(self) -> [f32; 4] {
        [self.low[0], self.low[1], self.high[0], self.high[1]]
    }

    /// Its first texel and its extent, on a map this many texels across. It must be whole texels.
    pub(in crate::synthetic) fn texels(self, size: u32) -> [u32; 4] {
        let place = |clip: f32| {
            #[expect(
                clippy::cast_possible_truncation,
                clippy::cast_sign_loss,
                reason = "held between zero and the map's size"
            )]
            let texel = ((clip * 0.5 + 0.5) * size as f32)
                .round()
                .clamp(0.0, size as f32) as u32;
            texel
        };
        let [left, right] = [self.low[0], self.high[0]].map(place);
        // A map's first row is the top of its clip space.
        let [top, bottom] = [-self.high[1], -self.low[1]].map(place);
        [left, top, right - left, bottom - top]
    }
}

/// What a picture does to one map.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(in crate::synthetic) enum Redraw {
    /// It holds what this picture needs.
    Keep,
    Part(Patch),
    Whole,
}

impl Redraw {
    pub(in crate::synthetic) fn patch(self) -> Option<Patch> {
        match self {
            Self::Keep => None,
            Self::Part(patch) => Some(patch),
            Self::Whole => Some(Patch::WHOLE),
        }
    }
}

/// Where a picture wants one map drawn from.
#[derive(Clone, Copy, Debug)]
pub(in crate::synthetic) struct Raster {
    pub(in crate::synthetic) matrix: Mat4,
    /// Texels across the map.
    pub(in crate::synthetic) size: u32,
    /// Metres across a texel.
    pub(in crate::synthetic) texel: f32,
    /// The narrowest caster it draws, in metres.
    pub(in crate::synthetic) least_width: f32,
}

impl Raster {
    /// The part of this map that a caster in the box may be drawn on.
    fn patch_of(&self, low: Vec3, high: Vec3) -> Patch {
        let (centre, half) = ((low + high) * 0.5, (high - low) * 0.5);
        let along = |row: usize| {
            let row = self.matrix.row(row);
            let at = row.truncate().dot(centre) + row.w;
            let reach = row.truncate().abs().dot(half);
            (at - reach, at + reach)
        };
        // A caster under every receiver of the map shades none of them.
        if along(2).1 < 0.0 {
            return Patch::EMPTY;
        }
        let margin = PATCH_MARGIN * 2.0 / self.size as f32;
        let (left, right) = along(0);
        let (bottom, top) = along(1);
        let patch = Patch {
            low: [left, bottom].map(|edge| (edge - margin).max(-1.0)),
            high: [right, top].map(|edge| (edge + margin).min(1.0)),
        };
        if patch.is_empty() {
            Patch::EMPTY
        } else {
            patch
        }
    }
}

/// One map as the last submitted picture left it.
#[derive(Clone, Copy, Debug)]
struct Sheet {
    /// What it was drawn from. `None` when what it holds is not known.
    drawn: Option<Mat4>,
    /// Where a caster has moved since.
    stale: Patch,
    /// How far, in metres: the farthest any caster moved in each picture, added up.
    owed: f32,
    /// For how many pictures a caster has had another level of detail.
    waited: u8,
}

impl Sheet {
    const UNKNOWN: Self = Self {
        drawn: None,
        stale: Patch::EMPTY,
        owed: 0.0,
        waited: 0,
    };
}

/// A row as the last submitted picture drew it.
#[derive(Clone, Copy)]
struct Was {
    slot: u32,
    record: InstanceRecord,
    caster: CasterBox,
    /// The mesh under the row has new geometry.
    reshaped: bool,
}

/// Something that casts, where it was or where it is.
#[derive(Clone, Copy)]
struct Change {
    low: Vec3,
    high: Vec3,
    /// How far it moved, in metres. Infinite for one that came, went or changed shape.
    moved: f32,
    width: f32,
}

/// Everything that casts and does not stand where the last submitted picture drew it.
#[derive(Default)]
struct Changes {
    moved: Vec<Change>,
    /// One that stands for all of them: round every box, as far as the farthest, as wide as the
    /// widest.
    all: Option<Change>,
    /// What casts at another level of detail, which can wait.
    detail: Vec<(Vec3, Vec3)>,
}

impl Changes {
    fn push(&mut self, change: Change) {
        self.all = Some(self.all.map_or(change, |all| Change {
            low: all.low.min(change.low),
            high: all.high.max(change.high),
            moved: all.moved.max(change.moved),
            width: all.width.max(change.width),
        }));
        self.moved.push(change);
    }
}

/// The rows the scene draws now, and the moment between ticks at which it draws them.
#[derive(Clone, Copy)]
pub(in crate::synthetic) struct Rows<'a> {
    pub(in crate::synthetic) records: &'a [InstanceRecord],
    /// The row each slot holds.
    pub(in crate::synthetic) places: &'a [u32],
    pub(in crate::synthetic) casters: Option<&'a [CasterBox]>,
    /// Whether any row needs its far faces drawn.
    pub(in crate::synthetic) two_sided: bool,
}

impl Rows<'_> {
    pub(in crate::synthetic) fn row(&self, slot: u32) -> &InstanceRecord {
        &self.records[self.places[slot as usize] as usize]
    }

    fn caster(&self, slot: u32) -> CasterBox {
        super::super::caster_box(self.casters, slot as usize)
    }
}

struct Planned {
    sheets: [Sheet; SHEETS],
    drew: [bool; SHEETS],
    alpha: f32,
    two_sided: bool,
}

pub(in crate::synthetic) struct Kept {
    sheets: [Sheet; SHEETS],
    /// Rows that were uploaded since the last submitted picture, each once.
    was: Vec<Was>,
    noted: Vec<bool>,
    /// Rows between two poses, which stand somewhere else in every picture.
    moving: Vec<u32>,
    in_motion: Vec<bool>,
    /// The moment between ticks that this picture shows, and that the last one showed.
    alpha: f32,
    drawn_alpha: f32,
    drawn_two_sided: bool,
    planned: Option<Planned>,
}

impl Kept {
    pub(super) fn new(instances: &[InstanceRecord]) -> Self {
        let mut kept = Self {
            sheets: [Sheet::UNKNOWN; SHEETS],
            was: Vec::new(),
            noted: vec![false; instances.len()],
            moving: Vec::new(),
            in_motion: vec![false; instances.len()],
            alpha: 1.0,
            drawn_alpha: 1.0,
            drawn_two_sided: false,
            planned: None,
        };
        for (slot, instance) in (0..).zip(instances) {
            kept.follow(slot, instance);
        }
        kept
    }

    pub(in crate::synthetic) fn present(&mut self, alpha: f32) {
        self.alpha = alpha;
    }

    /// Remember a row as it was drawn, before a new one takes its place.
    pub(in crate::synthetic) fn note(&mut self, slot: u32, rows: &Rows<'_>, reshaped: bool) {
        let Some(noted) = self.noted.get_mut(slot as usize) else {
            return;
        };
        if std::mem::replace(noted, true) {
            if reshaped && let Some(was) = self.was.iter_mut().find(|was| was.slot == slot) {
                was.reshaped = true;
            }
            return;
        }
        self.was.push(Was {
            slot,
            record: *rows.row(slot),
            caster: rows.caster(slot),
            reshaped,
        });
    }

    /// Follow a row that was uploaded.
    pub(in crate::synthetic) fn follow(&mut self, slot: u32, now: &InstanceRecord) {
        let moves = now.is_active()
            && (now.previous[3].map(f32::to_bits) != now.current[3].map(f32::to_bits)
                || now.basis_blends());
        if let Some(moving) = self.in_motion.get_mut(slot as usize)
            && !std::mem::replace(moving, moves)
            && moves
        {
            self.moving.push(slot);
        }
    }

    /// Draw every map whole next time.
    pub(in crate::synthetic) fn forget(&mut self) {
        self.sheets = [Sheet::UNKNOWN; SHEETS];
        self.planned = None;
    }

    /// Choose what of each map this picture draws. `None` is a map it neither draws nor reads.
    pub(super) fn plan(
        &mut self,
        rasters: &[Option<Raster>; SHEETS],
        rows: &Rows<'_>,
        contributed: &CasterChanges,
    ) -> [Redraw; SHEETS] {
        if let Some(lost) = self.planned.take() {
            for (sheet, _) in self
                .sheets
                .iter_mut()
                .zip(lost.drew)
                .filter(|(_, drew)| *drew)
            {
                *sheet = Sheet::UNKNOWN;
            }
        }
        // The pipelines that cull a caster's far side leave other depths than the ones that draw both.
        let two_sided = rows.two_sided;
        if two_sided != self.drawn_two_sided {
            self.sheets = [Sheet::UNKNOWN; SHEETS];
        }
        let changes = self.changes(rows, contributed);
        let mut sheets = self.sheets;
        let redraws = std::array::from_fn(|index| {
            let sheet = &mut sheets[index];
            let Some(raster) = &rasters[index] else {
                *sheet = Sheet::UNKNOWN;
                return Redraw::Keep;
            };
            let patience = DETAIL_PICTURES.saturating_add(u8::try_from(index).unwrap_or(0));
            let redraw = sheet.follow(raster, &changes, patience);
            if redraw != Redraw::Keep {
                *sheet = Sheet {
                    // Casters nobody vouches for may stand anywhere in the next picture.
                    drawn: (!contributed.unknown()).then_some(raster.matrix),
                    ..Sheet::UNKNOWN
                };
            }
            redraw
        });
        self.planned = Some(Planned {
            sheets,
            drew: redraws.map(|redraw| redraw != Redraw::Keep),
            alpha: self.alpha,
            two_sided,
        });
        redraws
    }

    /// The last plan's commands are on their way to the device.
    pub(in crate::synthetic) fn submitted(&mut self) {
        let Some(planned) = self.planned.take() else {
            return;
        };
        self.sheets = planned.sheets;
        self.drawn_alpha = planned.alpha;
        self.drawn_two_sided = planned.two_sided;
        for was in self.was.drain(..) {
            self.noted[was.slot as usize] = false;
        }
        let in_motion = &self.in_motion;
        self.moving.retain(|&slot| in_motion[slot as usize]);
    }

    /// Every caster that does not stand where the last submitted picture drew it.
    fn changes(&self, rows: &Rows<'_>, contributed: &CasterChanges) -> Changes {
        let mut changes = Changes::default();
        for was in &self.was {
            let now = rows.row(was.slot);
            let caster = rows.caster(was.slot);
            let same = !was.reshaped
                && was.caster == caster
                && was.record.mesh() == now.mesh()
                && was.record.is_active() == now.is_active()
                && was.record.casts_shadow() == now.casts_shadow();
            push_row(
                &mut changes,
                (&was.record, was.caster, self.drawn_alpha),
                (now, caster, self.alpha),
                same,
            );
        }
        if self.alpha.to_bits() != self.drawn_alpha.to_bits() {
            for &slot in &self.moving {
                if self.in_motion[slot as usize] && !self.noted[slot as usize] {
                    let (row, caster) = (rows.row(slot), rows.caster(slot));
                    push_row(
                        &mut changes,
                        (row, caster, self.drawn_alpha),
                        (row, caster, self.alpha),
                        true,
                    );
                }
            }
        }
        for &(bounds, moved) in contributed.boxes() {
            let (low, high) = corners(bounds);
            changes.push(Change {
                low,
                high,
                moved,
                width: f32::INFINITY,
            });
        }
        changes
            .detail
            .extend(contributed.details().iter().copied().map(corners));
        if contributed.unknown() {
            changes.push(Change {
                low: Vec3::splat(-1e15),
                high: Vec3::splat(1e15),
                moved: f32::INFINITY,
                width: f32::INFINITY,
            });
        }
        changes
    }
}

fn corners(bounds: ShadowBounds) -> (Vec3, Vec3) {
    bounds.corners().map(Vec3::from_array).into()
}

/// Add a row's box where it was and where it is, unless it stands where it stood.
fn push_row(
    changes: &mut Changes,
    (was, was_box, then): (&InstanceRecord, CasterBox, f32),
    (now, now_box, alpha): (&InstanceRecord, CasterBox, f32),
    same: bool,
) {
    let models = [was.presented(then), now.presented(alpha)];
    let moved = if same {
        let [before, after] = models.map(|model| Mat4::from_cols_array_2d(&model));
        let side = now_box.axis_reach();
        let turned: f32 = (0..3)
            .map(|axis| (after.col(axis) - before.col(axis)).truncate().length() * side[axis])
            .sum();
        turned + (after.w_axis - before.w_axis).truncate().length()
    } else {
        f32::INFINITY
    };
    if moved == 0.0 {
        return;
    }
    let mut boxes = [(was, was_box), (now, now_box)]
        .into_iter()
        .zip(models)
        .filter(|((record, _), _)| record.is_active() && record.casts_shadow())
        .map(|((record, caster), model)| {
            let [x, y, z, at] = model.map(|column| Vec4::from_array(column).truncate());
            let [a, b, c] = caster.half;
            let half = x.abs() * a + y.abs() * b + z.abs() * c;
            let centre = at + x * caster.center[0] + y * caster.center[1] + z * caster.center[2];
            Change {
                low: centre - half,
                high: centre + half,
                moved,
                width: CasterBox::world_cast_width(caster.cast_width, record),
            }
        });
    match (boxes.next(), boxes.next()) {
        (Some(one), Some(other)) if same => changes.push(Change {
            low: one.low.min(other.low),
            high: one.high.max(other.high),
            moved,
            width: one.width.max(other.width),
        }),
        (one, other) => one
            .into_iter()
            .chain(other)
            .for_each(|change| changes.push(change)),
    }
}

impl Sheet {
    /// Take this picture's changes and say what to draw. It may put a caster's new level of
    /// detail off for `patience` pictures.
    fn follow(&mut self, raster: &Raster, changes: &Changes, patience: u8) -> Redraw {
        if self.drawn != Some(raster.matrix) {
            return Redraw::Whole;
        }
        for &(low, high) in &changes.detail {
            let patch = raster.patch_of(low, high);
            if !patch.is_empty() {
                self.stale = self.stale.union(patch);
                self.waited = self.waited.max(1);
            }
        }
        if self.waited > 0 {
            self.waited = self.waited.saturating_add(1);
        }
        let visible = VISIBLE_TEXELS * raster.texel;
        // The vertex stage throws a narrower caster out. Leave it a little room to differ.
        let draws = |change: &&Change| change.width >= raster.least_width * 0.999;
        match changes.all.as_ref().filter(draws) {
            // None went far enough to matter yet, so there is no need to look at each.
            Some(all) if self.waited < patience && self.owed + all.moved < visible => {
                let patch = raster.patch_of(all.low, all.high);
                if !patch.is_empty() {
                    self.stale = self.stale.union(patch);
                    self.owed += all.moved;
                }
            }
            Some(_) => {
                let mut farthest = 0.0_f32;
                for change in changes.moved.iter().filter(draws) {
                    let patch = raster.patch_of(change.low, change.high);
                    if patch.is_empty() {
                        continue;
                    }
                    farthest = farthest.max(change.moved);
                    self.stale = self.stale.union(patch);
                    if self.owed + farthest >= visible && self.stale.share() > WHOLE_SHARE {
                        return Redraw::Whole;
                    }
                }
                self.owed += farthest;
            }
            None => {}
        }
        if self.stale.is_empty() || (self.owed < visible && self.waited < patience) {
            Redraw::Keep
        } else if self.stale.share() > WHOLE_SHARE {
            Redraw::Whole
        } else {
            Redraw::Part(self.stale.to_texels(raster.size))
        }
    }
}

#[cfg(test)]
mod tests;
