//! Sparse picture-local overrides for retained world rows.

use super::{
    FrameInput, GpuRow, Missing, SpritePass, SpriteRow, SpriteScene, SpriteWorld, WorldRow, pack,
    world::{SpritePose, valid_colour},
    write_rows,
};
use crate::sprite::{SpriteAppearanceChange, SpriteFrameStats};

#[derive(Default)]
pub(super) struct PictureRows {
    rows: Vec<Option<PictureRow>>,
    slots: Vec<u32>,
    next: Vec<u32>,
    /// Slots whose packed row changed in this picture, written in runs.
    dirty: Vec<u32>,
    serial: u64,
}

#[derive(Clone, Copy)]
struct PictureRow {
    serial: u64,
    art: Option<WorldArt>,
}

#[derive(Clone, Copy)]
pub(super) struct WorldArt {
    pub(super) input: Result<FrameInput, Missing>,
    row: SpriteRow,
    pose: Option<SpritePose>,
    scale: [f32; 2],
    offset: [f32; 2],
    turn: Option<f32>,
}

impl WorldArt {
    pub(super) fn pack(self, previous: SpritePose) -> Option<GpuRow> {
        let mut gpu = pack(self.input.ok()?, self.row, self.pose.unwrap_or(previous));
        gpu.picture_scale = self.scale;
        gpu.picture_offset = self.offset;
        if let Some(turn) = self.turn {
            // Both endpoints turn together: the interpolated delta is unchanged.
            gpu.rotation = add_turn(gpu.rotation, turn);
        }
        Some(gpu)
    }
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "one normalized turn fits in f32 GPU radians"
)]
fn add_turn(rotation: f32, turn: f32) -> f32 {
    ((f64::from(rotation) + f64::from(turn)) % std::f64::consts::TAU) as f32
}

impl SpritePass {
    pub(super) fn world_art(
        &self,
        scene: &SpriteScene,
        slot: u32,
        row: &WorldRow,
    ) -> Option<WorldArt> {
        if let Some(Some(picture)) = self.picture.rows.get(slot as usize) {
            return picture.art;
        }
        Some(WorldArt {
            input: self.resolve(scene, row.current),
            row: row.current,
            pose: None,
            scale: [1.0; 2],
            offset: [0.0; 2],
            turn: None,
        })
    }

    pub(super) fn apply_appearance(
        &mut self,
        queue: &wgpu::Queue,
        scene: &SpriteScene,
        world: &SpriteWorld,
        changes: &[SpriteAppearanceChange],
        repack_world: bool,
        stats: &mut SpriteFrameStats,
    ) {
        if changes.is_empty() && self.picture.slots.is_empty() {
            return;
        }
        let serial = self.picture.serial.wrapping_add(1);
        self.picture.serial = serial;
        for change in changes {
            let slot = change.slot as usize;
            let Some(base) = world.appearance_target(change).filter(|_| {
                change.tint.is_none_or(valid_colour)
                    && change.turn.is_none_or(f32::is_finite)
                    && change.flash.is_none_or(valid_colour)
                    && change.pose.is_none_or(|pose| {
                        pose.position.iter().all(|axis| axis.is_finite())
                            && pose.scale.into_iter().all(f32::is_finite)
                            && pose.rotation.is_finite()
                    })
                    && change
                        .scale_multiplier
                        .into_iter()
                        .flatten()
                        .all(f32::is_finite)
                    && change
                        .pivot_offset
                        .into_iter()
                        .flatten()
                        .all(f32::is_finite)
                    && !self
                        .picture
                        .rows
                        .get(slot)
                        .is_some_and(|row| row.is_some_and(|row| row.serial == serial))
            }) else {
                stats.dropped_appearance_changes =
                    stats.dropped_appearance_changes.saturating_add(1);
                continue;
            };
            // Scenes that never style a world row do not allocate override storage.
            if self.picture.rows.is_empty() {
                self.picture.rows.resize(self.world_capacity, None);
                self.picture.slots.reserve_exact(self.world_capacity);
                self.picture.next.reserve_exact(self.world_capacity);
                self.picture.dirty.reserve_exact(self.world_capacity);
            }
            let art = (!change.hidden).then(|| {
                let mut row = base.current;
                if let Some(pose) = change.pose {
                    row.position = pose.position;
                    row.scale = pose.scale;
                    row.rotation = pose.rotation;
                }
                if let Some(frame) = change.frame {
                    row.sheet = frame.sheet;
                    row.frame = frame.frame;
                }
                if let Some(tint) = change.tint {
                    row.tint = tint;
                }
                if let Some(flash) = change.flash {
                    row.flash = flash;
                }
                let mut scale = change.scale_multiplier.unwrap_or([1.0; 2]);
                if change.flip_x {
                    scale[0] = -scale[0];
                }
                if change.flip_y {
                    scale[1] = -scale[1];
                }
                WorldArt {
                    input: self.resolve(scene, row),
                    row,
                    pose: change.pose,
                    scale,
                    offset: change.pivot_offset.unwrap_or([0.0; 2]),
                    turn: change.turn,
                }
            });
            self.picture.rows[slot] = Some(PictureRow { serial, art });
            stats.appearance_changes = stats.appearance_changes.saturating_add(1);
            self.picture.next.push(change.slot);
            if !repack_world {
                self.stage_picture_row(scene, change.slot, base);
            }
        }
        for index in 0..self.picture.slots.len() {
            let slot = self.picture.slots[index];
            let saved = &mut self.picture.rows[slot as usize];
            if saved.is_some_and(|row| row.serial == serial) {
                continue;
            }
            *saved = None;
            if !repack_world && let Some(base) = world.live_row(slot) {
                self.stage_picture_row(scene, slot, base);
            }
        }
        std::mem::swap(&mut self.picture.slots, &mut self.picture.next);
        self.picture.next.clear();
        self.write_picture_rows(queue, stats);
    }

    /// Write the staged rows as one queue write for each run of adjacent
    /// slots, so a picture that changes N rows costs N row copies and a few
    /// writes, never N writes.
    fn write_picture_rows(&mut self, queue: &wgpu::Queue, stats: &mut SpriteFrameStats) {
        let dirty = &mut self.picture.dirty;
        if dirty.is_empty() {
            return;
        }
        dirty.sort_unstable();
        let mut first = dirty[0] as usize;
        let mut end = first + 1;
        for &slot in &dirty[1..] {
            let slot = slot as usize;
            if slot != end {
                stats.world_upload_bytes +=
                    write_rows(queue, &self.rows, &self.cpu_rows, first, end);
                first = slot;
            }
            end = slot + 1;
        }
        stats.world_upload_bytes += write_rows(queue, &self.rows, &self.cpu_rows, first, end);
        stats.world_upload_rows += u32::try_from(dirty.len()).unwrap_or(u32::MAX);
        dirty.clear();
    }

    fn stage_picture_row(&mut self, scene: &SpriteScene, slot: u32, base: &WorldRow) {
        let Some(row) = self
            .world_art(scene, slot, base)
            .and_then(|art| art.pack(base.previous))
        else {
            return;
        };
        let index = slot as usize;
        if bytemuck::bytes_of(&row) != bytemuck::bytes_of(&self.cpu_rows[index]) {
            self.cpu_rows[index] = row;
            self.picture.dirty.push(slot);
        }
    }
}
