use super::{ADMISSION_ROW, CLASS_TEXELS, HEADER, HOLLOW_START};
use glam::DVec3;

/// The ground admitted to mirror ranking, from the film's submitted field.
#[derive(Clone, Copy)]
pub(in crate::wet_ground) struct Ground<'a> {
    rows: &'a [[f32; 4]],
    cells: &'a [[f32; 4]],
    origin: [f64; 2],
    spacing: f64,
    width: usize,
    height: usize,
}

pub(crate) struct MirrorFilm<'a>(Ground<'a>);

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "field indices are packed exact nonnegative integers; negative labels are tested"
)]
impl<'a> MirrorFilm<'a> {
    pub(crate) fn new(rows: &'a [[f32; 4]], field: &'a [[f32; 4]]) -> Option<Self> {
        if rows[ADMISSION_ROW][2] == 0.0 {
            return None;
        }
        let [x, z, spacing, width] = rows[2];
        let [offset, height, ..] = rows[3];
        let width = width as usize;
        let height = height as usize;
        let start = offset as usize - rows.len();
        Some(Self(Ground {
            rows,
            cells: &field[start..start + width * height],
            origin: [f64::from(x), f64::from(z)],
            spacing: f64::from(spacing),
            width,
            height,
        }))
    }

    pub(crate) fn matches(&self, hollows: &thrum_water_model::Hollows) -> bool {
        let (origin, spacing, size) = hollows.lattice();
        size == [self.0.width, self.0.height]
            && (spacing - self.0.spacing).abs() < 1e-6
            && origin
                .into_iter()
                .zip(self.0.origin)
                .all(|(origin, packed)| (origin - packed).abs() < self.0.spacing * 0.1)
    }

    pub(crate) fn levels(&self) -> impl Iterator<Item = (usize, f64)> + '_ {
        self.0
            .cells
            .iter()
            .enumerate()
            .filter_map(|(id, &cell)| self.admits(cell).then_some((id, f64::from(cell[0]))))
    }

    pub(crate) fn height(&self, point: DVec3) -> Option<f64> {
        let grid = [(point.x - self.0.origin[0]), (point.z - self.0.origin[1])]
            .map(|coordinate| coordinate / self.0.spacing);
        if grid[0] < 0.0
            || grid[0] >= self.0.width as f64
            || grid[1] < 0.0
            || grid[1] >= self.0.height as f64
        {
            return None;
        }
        let cell = self.0.cells[grid[1] as usize * self.0.width + grid[0] as usize];
        self.admits(cell).then_some(f64::from(cell[0]))
    }

    // Reject dry classes and both the submerged and held regions. Coverage
    // inside an open cell is filtered by the film shader at pixel resolution.
    fn admits(&self, [bed, label, class, pit]: [f32; 4]) -> bool {
        let first = HEADER + CLASS_TEXELS * class as usize;
        let shape = self.0.rows[first];
        let appearance = self.0.rows[first + 1];
        if shape[0] <= 0.0
            || self.0.rows[first + 2][0] <= 0.0
            || (appearance[3] > shape[3] && bed >= appearance[3])
        {
            return false;
        }
        if label >= 0.0 {
            let [level, mark, ..] = self.0.rows[HOLLOW_START + label as usize];
            let datum = self.0.rows[ADMISSION_ROW][3];
            if (level > pit - datum && bed - datum < level)
                || (mark > pit - datum && bed - datum < mark)
            {
                return false;
            }
        }
        true
    }
}
