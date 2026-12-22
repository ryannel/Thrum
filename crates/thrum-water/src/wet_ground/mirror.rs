use super::{ADMISSION_ROW, CLASS_TEXELS, HEADER, HOLLOW_START};
use glam::{DVec3, Vec2, Vec3};

mod index;
pub(crate) use index::FilmIndex;

/// The ground admitted to mirror ranking, from the film's submitted field.
#[derive(Clone, Copy)]
pub(in crate::wet_ground) struct Ground<'a> {
    rows: &'a [[f32; 4]],
    cells: &'a [[f32; 4]],
    field: &'a [[f32; 4]],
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
            field,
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

    pub(crate) fn membership_rows(&self) -> &[[f32; 4]] {
        &self.0.rows[HEADER..]
    }

    fn cell_at(&self, point: DVec3) -> Option<usize> {
        let grid = [(point.x - self.0.origin[0]), (point.z - self.0.origin[1])]
            .map(|coordinate| coordinate / self.0.spacing);
        if grid[0] < 0.0
            || grid[0] >= self.0.width as f64
            || grid[1] < 0.0
            || grid[1] >= self.0.height as f64
        {
            return None;
        }
        Some(grid[1] as usize * self.0.width + grid[0] as usize)
    }

    pub(crate) fn lattice(&self) -> ([f64; 2], f64, [usize; 2]) {
        let ground = self.0;
        (ground.origin, ground.spacing, [ground.width, ground.height])
    }

    pub(crate) fn bed(&self, id: usize) -> f64 {
        f64::from(self.0.cells[id][0])
    }

    pub(crate) fn height(&self, point: DVec3) -> Option<f64> {
        let id = self.cell_at(point)?;
        let cell = self.0.cells[id];
        self.admits(id, cell, [point.x, point.z], self.slope(id))
            .then_some(f64::from(cell[0]))
    }

    fn tile_surface(&self, id: usize) -> Option<f32> {
        let rows = self.0.rows;
        (rows[0][1] < 0.0).then(|| rows[rows[0][0] as usize + id][0])
    }

    fn slope(&self, id: usize) -> f32 {
        let ground = self.0;
        let [x, z] = [id % ground.width, id / ground.width];
        let lo = [x.saturating_sub(1), z.saturating_sub(1)];
        let hi = [
            (x + 1).min(ground.width - 1),
            (z + 1).min(ground.height - 1),
        ];
        let bed = |x: usize, z: usize| ground.cells[z * ground.width + x][0];
        let axis = |rise: f32, along: usize| {
            if hi[along] == lo[along] {
                0.0
            } else {
                rise / ((hi[along] - lo[along]) as f32 * ground.spacing as f32)
            }
        };
        axis(bed(hi[0], z) - bed(lo[0], z), 0).hypot(axis(bed(x, hi[1]) - bed(x, lo[1]), 1))
    }

    fn exposure(&self, x: f64, z: f64, bed: f32) -> f32 {
        crate::canopy::packed_exposure(
            Vec3::new(x as f32, bed, z as f32),
            self.0.rows,
            self.0.field,
        )
    }

    fn exposure_ranges(&self, id: usize, bed: f32, slope: f32) -> [[f32; 2]; 3] {
        let ground = self.0;
        let [x, z] = ground.origin;
        let step = ground.spacing;
        let x = (id % ground.width) as f64 * step + x;
        let z = (id / ground.width) as f64 * step + z;
        crate::canopy::packed_exposure_ranges(
            [
                Vec2::new(x as f32, z as f32),
                Vec2::new((x + step) as f32, (z + step) as f32),
            ],
            bed,
            sky_reach(slope),
            ground.rows,
            ground.field,
        )
    }

    // Reject dry classes and both the submerged and held regions. Coverage
    // inside an open cell is filtered by the film shader at pixel resolution.
    fn admits(
        &self,
        id: usize,
        [bed, label, class, pit]: [f32; 4],
        [x, z]: [f64; 2],
        slope: f32,
    ) -> bool {
        let first = HEADER + CLASS_TEXELS * class as usize;
        let shape = self.0.rows[first];
        let appearance = self.0.rows[first + 1];
        if shape[0] <= 0.0 || (appearance[3] > shape[3] && bed >= appearance[3]) {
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
        if let Some(depth) = self.tile_surface(id) {
            return depth > 0.0;
        }
        let [open, _, half, _] = self.0.rows[first + 2];
        let quarter = self.0.rows[first + 3][0];
        if open.max(half).max(quarter) <= 0.0 {
            return false;
        }
        let exposure = self.exposure(x, z, bed) * sky_reach(slope);
        film_surface([quarter, half, open], exposure) > lost_relief(shape, slope)
    }
}

fn sky_reach(slope: f32) -> f32 {
    0.25 + 0.75 * (1.0 + slope * slope).sqrt().recip()
}

fn film_surface([quarter, half, open]: [f32; 3], exposure: f32) -> f32 {
    let mix = |a: f32, b: f32, t: f32| (1.0 - t).mul_add(a, t * b);
    if exposure >= 0.5 {
        mix(half, open, 2.0 * exposure - 1.0)
    } else if exposure >= 0.25 {
        mix(quarter, half, 4.0 * exposure - 1.0)
    } else {
        quarter * (4.0 * exposure)
    }
}

fn lost_relief(shape: [f32; 4], slope: f32) -> f32 {
    shape[0] * (slope / shape[1].max(1e-20)).clamp(0.0, 1.0)
}
