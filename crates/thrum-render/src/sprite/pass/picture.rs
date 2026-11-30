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
    flip_x: bool,
}

impl WorldArt {
    pub(super) fn pack(mut self, mut previous: SpritePose) -> Option<GpuRow> {
        if self.flip_x {
            self.row.scale[0] = -self.row.scale[0];
            previous.scale[0] = -previous.scale[0];
        }
        Some(pack(self.input.ok()?, self.row, previous))
    }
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
            flip_x: false,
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
            }
            let art = (!change.hidden).then(|| {
                let mut row = base.current;
                if let Some(frame) = change.frame {
                    row.sheet = frame.sheet;
                    row.frame = frame.frame;
                }
                if let Some(tint) = change.tint {
                    row.tint = tint;
                }
                WorldArt {
                    input: self.resolve(scene, row),
                    row,
                    flip_x: change.flip_x,
                }
            });
            self.picture.rows[slot] = Some(PictureRow { serial, art });
            self.picture.next.push(change.slot);
            if !repack_world {
                self.upload_picture_row(queue, scene, change.slot, base, stats);
            }
        }
        for index in 0..self.picture.slots.len() {
            let slot = self.picture.slots[index];
            let saved = &mut self.picture.rows[slot as usize];
            if saved.is_some_and(|row| row.serial == serial) {
                continue;
            }
            *saved = None;
            if !repack_world {
                self.upload_picture_row(queue, scene, slot, world.row(slot), stats);
            }
        }
        std::mem::swap(&mut self.picture.slots, &mut self.picture.next);
        self.picture.next.clear();
    }

    fn upload_picture_row(
        &mut self,
        queue: &wgpu::Queue,
        scene: &SpriteScene,
        slot: u32,
        base: &WorldRow,
        stats: &mut SpriteFrameStats,
    ) {
        let Some(row) = self
            .world_art(scene, slot, base)
            .and_then(|art| art.pack(base.previous))
        else {
            return;
        };
        let index = slot as usize;
        if bytemuck::bytes_of(&row) != bytemuck::bytes_of(&self.cpu_rows[index]) {
            self.cpu_rows[index] = row;
            stats.world_upload_rows += 1;
            stats.world_upload_bytes +=
                write_rows(queue, &self.rows, &self.cpu_rows, index, index + 1);
        }
    }
}
