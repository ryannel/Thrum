//! Rows one picture places for itself, over the committed extraction.

use crate::{abi::InstanceRecord, extract::RenderRow};

use super::SyntheticScene;

/// Rows one picture places for itself, for things that a frame function moves instead of a tick.
///
/// A placed row stands exactly where it says in this picture and is not interpolated. Place a
/// row in every picture that shows it: a slot left alone goes back to its extracted row, or is
/// hidden when it has none. A row scaled away to nothing is hidden.
pub struct PictureRows<'a> {
    scene: &'a mut SyntheticScene,
    placed: &'a mut PlacedRows,
    dropped: usize,
}

/// Each row the last picture placed, with the committed record under it.
#[derive(Default)]
pub(crate) struct PlacedRows(Vec<(u32, InstanceRecord)>);

impl PictureRows<'_> {
    /// Place one row in this picture, over whatever the tick put in its slot. Returns whether
    /// the scene can draw it; a refused row is counted among the frame's dropped rows.
    pub fn place(&mut self, row: RenderRow) -> bool {
        let placed = self.write(row).is_some();
        self.dropped += usize::from(!placed);
        placed
    }

    fn write(&mut self, row: RenderRow) -> Option<()> {
        let position = row.relative_to([0.0; 3])?;
        let material = u32::try_from(row.visual)
            .ok()
            .filter(|row| (*row as usize) < self.scene.materials.len())?;
        let generation =
            u32::try_from(row.generation.checked_sub(1)? % u64::from(u32::MAX) + 1).ok()?;
        let instance = self.scene.instances.get_mut(row.slot as usize)?;
        let committed = *instance;
        if let Some(basis) = row.basis {
            if !basis.iter().flatten().all(|value| value.is_finite()) {
                return None;
            }
            let matrix = glam::Mat3::from_cols_array_2d(&basis);
            let normal = matrix.inverse().transpose();
            if normal.is_finite() {
                let normal = normal.to_cols_array_2d();
                for axis in 0..3 {
                    instance.current[axis][..3].copy_from_slice(&basis[axis]);
                    instance.normal[axis][..3].copy_from_slice(&normal[axis]);
                }
                instance.set_material(material);
                instance.set_generation(generation);
            } else {
                instance.deactivate();
            }
        }
        instance.current[3][..3].copy_from_slice(&position);
        instance.previous = instance.current;
        self.placed.0.push((row.slot, committed));
        Some(())
    }
}

impl SyntheticScene {
    /// Put back the rows the last picture placed, before an extraction is applied.
    pub(crate) fn restore_rows(&mut self, placed: &PlacedRows) {
        // Reversed, a row placed twice ends at its committed record.
        for (slot, row) in placed.0.iter().rev() {
            if let Some(instance) = self.instances.get_mut(*slot as usize) {
                *instance = *row;
            }
        }
    }

    /// Let `place` put this picture's rows over the restored ones, and list every slot that
    /// either picture touched for upload. Returns how many rows were refused.
    pub(crate) fn place_rows(
        &mut self,
        placed: &mut PlacedRows,
        changed_slots: &mut Vec<u32>,
        place: impl FnOnce(&mut PictureRows<'_>),
    ) -> usize {
        changed_slots.extend(placed.0.drain(..).map(|(slot, _)| slot));
        let mut rows = PictureRows {
            scene: self,
            placed,
            dropped: 0,
        };
        place(&mut rows);
        let dropped = rows.dropped;
        changed_slots.extend(placed.0.iter().map(|(slot, _)| *slot));
        changed_slots.sort_unstable();
        changed_slots.dedup();
        dropped
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const UNIT: [[f32; 3]; 3] = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];

    #[test]
    fn a_placed_row_lasts_one_picture() {
        let mut scene = SyntheticScene::grid(3).expect("scene");
        let committed = scene.instances.clone();
        let mut placed = PlacedRows::default();
        let mut changed = Vec::new();
        let row = RenderRow::new(1, 1, 7, [0.0, 5.0, 0.0], 0).with_basis(UNIT);
        let dropped = scene.place_rows(&mut placed, &mut changed, |rows| {
            assert!(rows.place(row));
            assert!(rows.place(RenderRow {
                basis: Some([[0.0; 3]; 3]),
                slot: 2,
                ..row
            }));
            assert!(!rows.place(RenderRow { slot: 99, ..row }));
            assert!(!rows.place(RenderRow {
                visual: u64::MAX,
                ..row
            }));
        });
        assert_eq!((dropped, changed.as_slice()), (2, &[1, 2][..]));
        assert_eq!(scene.instances[1].current[3][..3], [0.0, 5.0, 0.0]);
        assert_eq!(scene.instances[1].previous, scene.instances[1].current);
        assert!(!scene.instances[2].is_active());

        changed.clear();
        scene.restore_rows(&placed);
        scene.place_rows(&mut placed, &mut changed, |_| {});
        assert_eq!(changed, [1, 2]);
        assert_eq!(scene.instances, committed);
    }
}
